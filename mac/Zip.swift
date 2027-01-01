import Compression
import Foundation

// MARK: - Minimal zip: enough for a theme, with a limit on everything

/// Reads only loose files, stored or compressed the common way. Nothing is written here, and no size stated in the zip is accepted unchecked.
struct Zip {
    struct Entry { let name: String, method, crc, packed, size, at: Int }
    static let most = 40 << 20, each = 20 << 20, count = 64
    private let d: Data
    private(set) var entries: [String: Entry] = [:]

    init(_ data: Data) throws {
        d = Data(data); let bad = Flaw("O arquivo do tema está corrompido ou não é um tema do Discko.")
        guard d.count >= 22, d.count <= Self.most else { throw d.count < 22 ? bad : Flaw("O arquivo do tema passa de %@ MB.", Self.most >> 20) }
        guard let end = stride(from: d.count - 22, through: max(0, d.count - 22 - 65535), by: -1).first(where: { word($0, 4) == 0x06054b50 }),
              let n = word(end + 10, 2), let size = word(end + 12, 4), var p = word(end + 16, 4), p + size <= end else { throw bad }
        guard n <= Self.count else { throw Flaw("O tema tem arquivos demais (%@). O limite é %@.", n, Self.count) }
        var all: [Entry] = [], total = 0
        for _ in 0..<n {
            guard word(p, 4) == 0x02014b50, let flags = word(p + 8, 2), let method = word(p + 10, 2), let crc = word(p + 16, 4), let packed = word(p + 20, 4), let size = word(p + 24, 4),
                  let len = word(p + 28, 2), let extra = word(p + 30, 2), let note = word(p + 32, 2), let mode = word(p + 38, 4), let at = word(p + 42, 4), p + 46 + len <= d.count,
                  let name = String(data: d[(p + 46)..<(p + 46 + len)], encoding: .utf8) else { throw bad }
            p += 46 + len + extra + note
            if name.hasPrefix("__MACOSX/") || name.hasSuffix(".DS_Store") || name.hasSuffix("/") { continue } // Finder leftovers
            guard !name.hasPrefix("/"), !name.contains("\\"), !name.contains("\0"), !name.split(separator: "/", omittingEmptySubsequences: false).contains(where: { $0 == ".." || $0 == "." || $0.isEmpty }) else { throw Flaw("O tema tenta gravar fora da pasta dele (“%@”).", name.prefix(60)) }
            guard mode >> 28 != 0xA else { throw Flaw("O tema tem um atalho no lugar de um arquivo (“%@”).", name.prefix(60)) }
            guard flags & 1 == 0, method == 0 || method == 8 else { throw Flaw("O arquivo do tema usa senha ou uma compressão que o Discko não lê.") }
            guard size <= Self.each else { throw Flaw("“%@” passa de %@ MB.", name.prefix(60), Self.each >> 20) }
            total += size; guard total <= Self.most else { throw Flaw("O tema aberto passa de %@ MB.", Self.most >> 20) }
            all.append(Entry(name: name, method: method, crc: crc, packed: packed, size: size, at: at))
        }
        // Finder compresses the whole folder: drop that first level
        let tops = Set(all.map { $0.name.contains("/") ? String($0.name.split(separator: "/")[0]) : "" }), cut = tops.count == 1 ? (tops.first!.isEmpty ? 0 : tops.first!.count + 1) : 0
        for e in all { let k = String(e.name.dropFirst(cut)); guard entries.updateValue(e, forKey: k) == nil else { throw Flaw("O tema tem dois arquivos com o mesmo nome (“%@”).", k.prefix(60)) } }
    }
    private func word(_ i: Int, _ n: Int) -> Int? {
        guard i >= 0, i + n <= d.count else { return nil }
        return (0..<n).reduce(0) { $0 | Int(d[i + $1]) << (8 * $1) }
    }
    func read(_ name: String) throws -> Data? {
        guard let e = entries[name] else { return nil }
        let bad = Flaw("“%@” está corrompido.", name)
        guard word(e.at, 4) == 0x04034b50, let len = word(e.at + 26, 2), let extra = word(e.at + 28, 2) else { throw bad }
        let from = e.at + 30 + len + extra; guard from + e.packed <= d.count else { throw bad }
        let raw = d[from..<(from + e.packed)]; var out = Data(raw)
        if e.method == 8 { // one byte extra: if it gets used, the declared size was a lie
            out = Data(count: e.size + 1)
            let n = out.withUnsafeMutableBytes { o in raw.withUnsafeBytes { i in i.isEmpty ? 0 : compression_decode_buffer(o.bindMemory(to: UInt8.self).baseAddress!, e.size + 1, i.bindMemory(to: UInt8.self).baseAddress!, i.count, nil, COMPRESSION_ZLIB) } }
            out = out.prefix(n)
        }
        guard out.count == e.size, Self.crc(out) == e.crc else { throw bad }
        return Data(out)
    }

    private static let table: [UInt32] = (0..<256).map { (0..<8).reduce(UInt32($0)) { c, _ in c & 1 == 1 ? 0xEDB88320 ^ c >> 1 : c >> 1 } }
    static func crc(_ d: Data) -> Int { Int(~d.reduce(~UInt32(0)) { table[Int(($0 ^ UInt32($1)) & 255)] ^ $0 >> 8 }) }
    /// Without compressing: the photos already come compressed.
    static func pack(_ files: [(String, Data)]) -> Data {
        var out = Data(), dir = Data()
        func put(_ o: inout Data, _ v: Int, _ n: Int) { for i in 0..<n { o.append(UInt8(truncatingIfNeeded: v >> (8 * i))) } }
        for (name, body) in files {
            let at = out.count, n = Data(name.utf8), sum = crc(body)
            func head(_ o: inout Data) { for (v, s) in [(20, 2), (0x800, 2), (0, 2), (0, 2), (0x5A21, 2), (sum, 4), (body.count, 4), (body.count, 4), (n.count, 2), (0, 2)] { put(&o, v, s) } }
            put(&out, 0x04034b50, 4); head(&out); out.append(n); out.append(body)
            put(&dir, 0x02014b50, 4); put(&dir, 20, 2); head(&dir); for (v, s) in [(0, 2), (0, 2), (0, 2), (0, 4), (at, 4)] { put(&dir, v, s) }; dir.append(n)
        }
        let at = out.count; out.append(dir); put(&out, 0x06054b50, 4)
        for (v, s) in [(0, 2), (0, 2), (files.count, 2), (files.count, 2), (dir.count, 4), (at, 4), (0, 2)] { put(&out, v, s) }
        return out
    }
}
