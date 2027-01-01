import AppKit
import CryptoKit

/// Apple's Music app, through macOS events. Only queried if it is already open.
final class AppleMusic: Source {
    let bundleID = "com.apple.Music"
    private let osascript = URL(fileURLWithPath: "/usr/bin/osascript")
    /// Music announces every change; this is the fallback when it won't let us read a streaming track.
    var noted: [AnyHashable: Any] = [:]
    /// Track and position from the last reading; also covers the one saved from last time.
    private var last: (id: String, at: Int)? = {
        guard let h = UserDefaults.standard.dictionary(forKey: "ultima"), let k = h["key"] as? String, k.hasPrefix("am:"), let id = k.dropFirst(3).split(separator: "\n", omittingEmptySubsequences: false).first, !id.isEmpty else { return nil }
        return (String(id), h["position"] as? Int ?? 0)
    }()
    private var arts: [String: String] = [:], asking = Set<String>()
    private static let shelf: URL = {
        let u = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Discko/capas")
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true); return u
    }()

    private let line = DispatchQueue(label: "discko.music")
    func read(_ done: @escaping (Info) -> Void) {
        guard let r = Remote(app) else { return done(["status": "idle"]) }
        line.async { [self] in
            let (p, e) = r.get(Remote.property("pPlS"), wait: 40), t = Remote.property("pTrk")
            func text(_ k: String) -> String { r.get(k, of: t)?.stringValue ?? "" }
            var out = "denied"
            if e != -1743 {
                let state = p.map { Remote.word($0.enumCodeValue) } ?? "kPSS"
                out = state == "kPSS" ? "stopped" : [state == "kPSp" ? "paused" : "playing", "\(Int((r.get("pPos")?.doubleValue ?? 0) * 1000))", "\(r.get("pVol")?.int32Value ?? 50)", "\(r.get("pShE")?.booleanValue ?? false)",
                    ["kRp1": "one", "kAll": "all"][Remote.word(r.get("pRpt")?.enumCodeValue ?? 0)] ?? "off", text("pPIS"), text("pnam"), text("pArt"), text("pAlb"),
                    "\(Int((r.get("pDur", of: t)?.doubleValue ?? 0) * 1000))", r.get("pLov", of: t).map { "\($0.booleanValue)" } ?? "none"].joined(separator: "\u{1F}")
            }
            DispatchQueue.main.async { done(out == "denied" ? ["status": "denied"] : self.parse(out)) }
        }
    }
    func parse(_ out: String) -> Info {
        var f = out.components(separatedBy: "\u{1F}")
        guard f.count == 11 else { return ["status": "idle"] }
        if f[6].isEmpty, let n = noted["Name"] as? String {
            f[6] = n; f[7] = noted["Artist"] as? String ?? ""; f[8] = noted["Album"] as? String ?? ""; f[9] = "\(noted["Total Time"] as? Int ?? 0)"
        }
        guard !f[6].isEmpty else { return ["status": "idle"] }
        if !f[5].isEmpty { last = (f[5], Int(f[1]) ?? 0) }
        var i: Info = ["status": "track", "playing": f[0] != "paused", "key": "am:" + [f[5], f[6], f[7], f[8]].joined(separator: "\n"), "title": f[6], "artist": f[7], "album": f[8],
                       "duration": Int(f[9]) ?? 0, "position": Int(f[1]) ?? 0, "volume": Int(f[2]) ?? 50, "shuffle": f[3] == "true",
                       "repeat": ["one": "track", "all": "context"][f[4]] ?? "off", "art": art(id: f[5], title: f[6], artist: f[7], album: f[8])]
        if f[10] != "none" { i["liked"] = f[10] == "true" }
        return i
    }

    /// Cover kept on disk; the first time it asks Music and, if Music has none, Apple's search.
    private func art(id: String, title: String, artist: String, album: String) -> String {
        let key = SHA256.hash(data: Data("\(artist)\n\(album.isEmpty ? title : album)".utf8)).prefix(10).map { String(format: "%02x", $0) }.joined()
        if let a = arts[key] { return a }
        let file = Self.shelf.appendingPathComponent(key)
        if FileManager.default.fileExists(atPath: file.path) { arts[key] = file.absoluteString; return file.absoluteString }
        guard asking.insert(key).inserted else { return "" }
        guard let r = Remote(app) else { asking.remove(key); return "" }
        line.async { [weak self] in
            let t = Remote.property("pTrk"), d = r.get("pPIS", of: t)?.stringValue == id ? r.get(Remote.property("pRaw", of: Remote.first("cArt", of: t)), wait: 15).0?.data : nil
            let ok = d.flatMap { CGImageSourceCreateWithData($0 as CFData, nil) }.map { CGImageSourceGetCount($0) > 0 } ?? false
            DispatchQueue.main.async {
                guard let self else { return }
                if ok, let d, (try? d.write(to: file, options: .atomic)) != nil { self.arts[key] = file.absoluteString; Self.prune(); return }
                self.search("\(artist) \(album.isEmpty ? title : album)") { if let u = $0 { self.arts[key] = u } else { DispatchQueue.main.asyncAfter(deadline: .now() + 30) { self.asking.remove(key) } } }
            }
        }
        return ""
    }
    private func search(_ q: String, _ done: @escaping (String?) -> Void) {
        var c = URLComponents(string: "https://itunes.apple.com/search")!
        c.queryItems = [.init(name: "term", value: q), .init(name: "entity", value: "song"), .init(name: "limit", value: "1"), .init(name: "country", value: Locale.current.region?.identifier ?? "US")]
        URLSession.shared.dataTask(with: c.url!) { d, _, _ in
            let j = d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? Info }, u = (j?["results"] as? [Info])?.first?["artworkUrl100"] as? String
            DispatchQueue.main.async { done(u.flatMap { $0.hasPrefix("https://") ? $0.replacingOccurrences(of: "100x100", with: "640x640") : nil }) }
        }.resume()
    }
    /// Keeps the 60 newest covers.
    private static func prune() {
        let k: Set<URLResourceKey> = [.contentModificationDateKey]
        func date(_ u: URL) -> Date { (try? u.resourceValues(forKeys: k))?.contentModificationDate ?? .distantPast }
        let all = ((try? FileManager.default.contentsOfDirectory(at: shelf, includingPropertiesForKeys: Array(k))) ?? []).sorted { date($0) > date($1) }
        for u in all.dropFirst(60) { try? FileManager.default.removeItem(at: u) }
    }

    func send(_ c: Command, done: @escaping () -> Void) {
        guard let r = Remote(app) else { return wake(for: c, done) }
        let act: () -> Void
        switch c {
        case .playpause: act = { [last, osascript, bundleID] in
            // freshly opened, Music doesn't remember what was playing and play does nothing: resume the track from the library
            guard let last, r.get("pPlS").map({ Remote.word($0.enumCodeValue) }) == "kPSS" else { r.send("hook", "PlPs"); return }
            let s = "on run argv\ntell application id \"\(bundleID)\"\nset l to (every track of library playlist 1 whose persistent ID is (item 1 of argv))\nif l is {} then\nplaypause\nelse\nplay item 1 of l\nrepeat 20 times\ndelay 0.1\nif player state is playing and player position > 0 then exit repeat\nend repeat\nset player position to ((item 2 of argv) as integer)\nend if\nend tell\nend run"
            run(osascript, ["-e", s, last.id, String(last.at / 1000)], ordered: true) { _, _ in }
        }
        case .next: act = { r.send("hook", "Next") }
        case .previous: act = { r.send("hook", "Prev") }
        case .seek(let ms): act = { r.set("pPos", .init(double: Double(ms) / 1000)) }
        case .volume(let v): act = { r.set("pVol", .init(int32: Int32(v))) }
        case .shuffle(let on): act = { r.set("pShE", .init(boolean: on)) }
        case .repeating(let m): act = { r.set("pRpt", .init(enumCode: Remote.code(["track": "kRp1", "context": "kAll"][m] ?? "kRpO"))) }
        case .like: act = { let t = Remote.property("pTrk"); r.set("pLov", .init(boolean: !(r.get("pLov", of: t)?.booleanValue ?? false)), of: t) }
        case .play, .playIn, .transfer: return done()
        case .search(let q, _):
            // plays it if it's in the library; otherwise opens Music's search
            var u = URLComponents(string: "music://music.apple.com/search")!; u.queryItems = [.init(name: "term", value: q)]
            let find = "on run argv\ntell application id \"\(bundleID)\"\nset r to search library playlist 1 for (item 1 of argv)\nif r is {} then\nopen location (item 2 of argv)\nactivate\nelse\nplay item 1 of r\nend if\nend tell\nend run"
            return run(osascript, ["-e", find, q, u.string ?? ""], ordered: true) { _, _ in done() }
        }
        line.async { act(); DispatchQueue.main.async(execute: done) }
    }
}
