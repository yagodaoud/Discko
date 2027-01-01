import AppKit
import CoreServices

// MARK: - Installed themes: one folder for each

extension Theme {
    /// The usual ones and those the person installed.
    static var shown: [Theme] { all + (Craft.stock + Craft.list).map(Theme.init) }
    init(_ p: Pack) {
        self.init(id: "tema:" + p.id, title: p.stock ? tr(p.name) : p.name, photo: ["day": "morning", "rain": "rain"][p.mood] ?? "night", palette: p.room.map { Palette($0.room, $0.light, $0.strength) }, swatch: p.swatch, pack: p)
    }
    /// An outside theme's name belongs to its author: it isn't translated.
    var name: String { pack.map { $0.stock ? tr($0.name) : $0.name } ?? tr(title) }
    func camera(tall: Bool) -> Camera { pack?.camera(tall: tall) ?? (tall ? .tall : .wide) }
    /// Image that moves on top of the room.
    var air: String { pack.map { ["leaves": "folhas", "rain": "chuva"][$0.weather] ?? "nada" } ?? room.air }
}

enum Craft {
    /// `DISCKO_THEMES` changes the folder in tests.
    static let home = ProcessInfo.processInfo.environment["DISCKO_THEMES"].map { URL(fileURLWithPath: $0) } ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Discko/temas")
    private(set) static var list: [Pack] = []
    /// The ones inside the app, in the same shape as outside ones.
    static let stock: [Pack] = ["discko-treehouse", "discko-spaceship"].compactMap { n in
        guard let u = Bundle.main.url(forResource: n, withExtension: nil, subdirectory: "themes"), var p = try? Pack(folder: u) else { return nil }; p.stock = true; return p
    }
    /// The photos that live inside the app: those of the built-in themes and of the scenes.
    private static let photos: [Data] = (stock.flatMap { p in p.images.compactMap { p.home?.appendingPathComponent($0) } } + (Bundle.main.urls(forResourcesWithExtension: "webp", subdirectory: "img") ?? [])).compactMap { try? Data(contentsOf: $0, options: .mappedIfSafe) }
    static func ours(_ d: Data) -> Bool { photos.contains(d) }
    /// Folders with a problem and what's wrong, for the notice in Settings.
    private(set) static var broken: [(String, String)] = []
    /// What is open in the editor or in a test, without installing.
    static var draft: Theme?
    private static var watch: Watch?, changed: () -> Void = {}

    static func theme(_ id: String) -> Theme? { if let d = draft, d.id == id { return d }; return (stock + list).first { "tema:" + $0.id == id }.map(Theme.init) }

    static func start(_ f: @escaping () -> Void) {
        changed = f; reload(); listen()
    }
    /// Only watches once the folder exists: whoever doesn't use themes pays nothing.
    private static func listen() { if watch == nil, FileManager.default.fileExists(atPath: home.path) { watch = Watch(home) { reload(); changed() } } }
    static func reload() {
        var out: [Pack] = [], bad: [(String, String)] = []
        for n in ((try? FileManager.default.contentsOfDirectory(atPath: home.path)) ?? []).sorted().prefix(200) where Pack.valid(id: n) {
            do {
                var p = try Pack(folder: home.appendingPathComponent(n)); p.id = n; out.append(p) // the folder says who it is: two equal ones don't fight
            } catch {
                bad.append((n, error.localizedDescription)); if let was = list.first(where: { $0.id == n }) { out.append(was) } // saved halfway: keep the last one that was good
            }
        }
        list = out.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }; broken = bad
    }
    /// Copies to the themes folder only what theme.json mentions.
    @discardableResult static func install(_ u: URL) throws -> Pack {
        var dir: ObjCBool = false; _ = FileManager.default.fileExists(atPath: u.path, isDirectory: &dir)
        let p = try Pack(u), z = dir.boolValue ? nil : try Zip(Pack.slurp(u, Zip.most, u.lastPathComponent)!)
        return try save(p) { n in
            guard let d = try z?.read(n) ?? (z == nil ? Pack.slurp(u.appendingPathComponent(n), Zip.each, n) : nil) else { throw Flaw("Falta a imagem “%@”.", n) }
            _ = try Picture.check(d, n); return d // checked again, now on the bytes about to be written
        }
    }
    @discardableResult static func save(_ p: Pack, _ read: (String) throws -> Data) throws -> Pack {
        let to = home.appendingPathComponent(p.id)
        try Pack.write(p.bundle(read), to: to); reload(); listen(); changed()
        return try Pack(folder: to)
    }
    static func export(_ p: Pack, to u: URL, _ read: (String) throws -> Data) throws { try Zip.pack(p.bundle(read)).write(to: u, options: .atomic) }
    static func remove(_ id: String) { try? FileManager.default.trashItem(at: home.appendingPathComponent(id), resultingItemURL: nil); reload(); changed() }
    /// "Ana's Room" → "ana-s-room-3f9c2a": the ending keeps two themes of the same name from erasing each other.
    static func id(for name: String) -> String {
        let s = name.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: nil).lowercased().map { $0.isASCII && ($0.isLetter || $0.isNumber) ? $0 : "-" }
        return (String(s).split(separator: "-").joined(separator: "-").prefix(40) + "-" + String(format: "%06x", Int.random(in: 0...0xffffff))).trimmingCharacters(in: CharacterSet(charactersIn: "-"))
    }

    private static var thumbs: [String: CGImage] = [:]
    static func thumb(_ p: Pack) -> CGImage? {
        if let i = thumbs[p.id + p.mark] { return i }
        guard let l = p.wide ?? p.tall, let u = p.home?.appendingPathComponent(l.image), let s = CGImageSourceCreateWithURL(u as CFURL, nil), let i = decode(s, max: 160) else { return nil }
        if thumbs.count > 60 { thumbs = [:] }; thumbs[p.id + p.mark] = i; return i
    }
    /// The theme's dot: the corner with the light, away from the blank papers. Without a light, the top of the photo.
    static func badge(_ p: Pack) -> CGImage? {
        let id = "badge " + p.id + p.mark; if let i = thumbs[id] { return i }
        guard let l = p.wide ?? p.tall, let u = p.home?.appendingPathComponent(l.image), let s = CGImageSourceCreateWithURL(u as CFURL, nil), let i = decode(s, max: 640) else { return nil }
        let k = CGFloat(i.width) / l.W, d = min(l.W, l.H) * 0.42, c = l.light ?? CGPoint(x: l.W * 0.45, y: l.H * 0.35)
        let x = max(0, min(l.W - d, c.x - d / 2)), y = max(0, min(l.H - d, c.y - d / 2)), out = i.cropping(to: CGRect(x: x * k, y: y * k, width: d * k, height: d * k)) ?? i
        thumbs[id] = out; return out
    }
    /// Lines for the editor's stage.
    static var lyrics: [Verse] { (0..<900).map { Verse(at: Double($0) * 4000, text: tr(["A letra da música aparece aqui", "um verso de cada vez", "na parede da sua sala"][$0 % 3])) } }
    /// Fake covers for the editor's stage: "amostra:0", "amostra:1"…
    static func sample(_ url: String) -> CGImage? {
        let n = abs(Int(url.dropFirst(8)) ?? 0), set = [(0x1e6070, 0xf3dfb8, 0xd65c30), (0x782846, 0xffb060, 0xf6e7cf), (0x2f5d3a, 0xe8d9a0, 0xc9643f), (0x3b2f6b, 0xff4fc0, 0x8fd3ff), (0xc98a2b, 0x3a2015, 0xfff3da), (0x23323c, 0x9fb6c4, 0xf0c27a)], (a, b, d) = set[n % set.count]
        return bitmap(500, 500) { c in
            c.setFillColor(hex(a)); c.fill(CGRect(x: 0, y: 0, width: 500, height: 500)); c.setFillColor(hex(b))
            switch n % 3 {
            case 0: for i in 0..<5 { c.setStrokeColor(hex(i % 2 == 0 ? b : d)); c.setLineWidth(22); c.strokeEllipse(in: CGRect(x: 250 - 40 - i * 40, y: 250 - 40 - i * 40, width: 80 + i * 80, height: 80 + i * 80)) }
            case 1: for i in 0..<6 { c.setFillColor(hex(i % 2 == 0 ? b : d)); c.fill(CGRect(x: 0, y: 60 + i * 72, width: 500, height: 34)) }
            default: c.fillEllipse(in: CGRect(x: 120, y: 80, width: 260, height: 260)); c.setFillColor(hex(d)); c.path([CGPoint(x: 0, y: 500), CGPoint(x: 190, y: 250), CGPoint(x: 330, y: 400), CGPoint(x: 420, y: 320), CGPoint(x: 500, y: 420), CGPoint(x: 500, y: 500)]); c.fillPath()
            }
        }
    }
}

/// Tells when something changes inside the folder. Costs nothing while all is quiet.
final class Watch {
    private var stream: FSEventStreamRef?, act: () -> Void
    init(_ u: URL, _ act: @escaping () -> Void) {
        self.act = act
        var c = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(), retain: nil, release: nil, copyDescription: nil)
        stream = FSEventStreamCreate(nil, { _, me, _, _, _, _ in Unmanaged<Watch>.fromOpaque(me!).takeUnretainedValue().act() }, &c, [u.path] as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.3, FSEventStreamCreateFlags(kFSEventStreamCreateFlagNone))
        if let stream { FSEventStreamSetDispatchQueue(stream, .main); FSEventStreamStart(stream) }
    }
    deinit { if let stream { FSEventStreamStop(stream); FSEventStreamInvalidate(stream); FSEventStreamRelease(stream) } }
}
