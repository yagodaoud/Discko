import AppKit
import ImageIO

// MARK: - Outside theme: a folder (or a .disckotheme, which is a zip of it) with theme.json and images. Only data, never code.

/// What's wrong with a theme, told to whoever made it.
struct Flaw: LocalizedError {
    let text: String
    init(_ s: String, _ v: Any...) { var t = tr(s); for x in v { if let r = t.range(of: "%@") { t.replaceSubrange(r, with: "\(x)".replacingOccurrences(of: "%@", with: "")) } }; text = t }
    var errorDescription: String? { text }
}

/// The record in the photo, with the same numbers as `Camera`.
struct Disc: Equatable {
    var cx, cy, a, b, d, k, e, k2: CGFloat
    /// The app paints the vinyl: the photo doesn't have one.
    var painted = false, pin: CGRect?
}

/// A photo and where each thing is in it. The width is always 2720 (landscape) or 1530 (portrait), so every stroke keeps its usual size.
struct Layout: Equatable {
    var image = "", H: CGFloat = 1530, tall = false
    var disc = Disc(cx: 970, cy: 1134, a: 299.3, b: 90, d: -38.5, k: 0.099, e: 285, k2: 0.031)
    var arm: CGPoint?, post = false, light: CGPoint?
    /// `blank`: the photo has white paper there, and the cover inherits its light.
    var sleeve: [CGPoint] = [], blank = true, cut: [Stroke] = []
    var shelf: [[CGPoint]] = [], shelfBlank = true
    /// No shelf in the photo: the covers float gently in the air.
    var float = false
    var lyrics: CGRect?
    /// What passes in front of everything: outlines, or an image with transparency.
    var front: [[CGPoint]] = [], mask: String?
    var W: CGFloat { tall ? 1530 : 2720 }

    /// A piece of outline: M (move), L (line) or Q (curve, with the control point).
    struct Stroke: Equatable { let kind: Character, to: CGPoint; var by = CGPoint.zero }
}

struct Pack {
    var id = "", name = "", author = "", link = "", license = "", source = ""
    /// Scene light: "day", "night" or "rain". Movement: "none", "leaves" or "rain".
    var mood = "night", weather = "none", swatch = [0xffb060, 0x3a2015]
    /// Color of the glow; without it, the usual amber.
    var light: Int?
    /// Color of the lyrics on the wall; without it, a white leaning towards the scene's light.
    var ink: Int?
    var room: (room: Int, light: Int, strength: CGFloat)?
    var wide: Layout?, tall: Layout?
    /// Where it came from and which version of the files: the room redoes the scene when that changes.
    var home: URL?, mark = ""
    /// Came with the app: the name is translated, and editing creates another theme.
    var stock = false
    /// In the editor the photos stay open, so the room can follow the drag.
    var pics: [String: CGImage] = [:]

    static let file = "theme.json", ext = "disckotheme", format = "discko-theme", version = 1
}

// MARK: - Reading

extension Pack {
    /// Folder or file. Everything is checked before any image is opened.
    init(_ u: URL) throws {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: u.path, isDirectory: &dir) else { throw Flaw("Não encontrei esse tema.") }
        if dir.boolValue { try self.init(folder: u) } else { try self.init(zip: Zip(Self.slurp(u, Zip.most, u.lastPathComponent)!)); home = nil }
    }
    init(folder u: URL) throws {
        try self.init { try Self.slurp(u.appendingPathComponent($0), $1, $0) }
        home = u
        mark = files.map { f in let a = try? FileManager.default.attributesOfItem(atPath: u.appendingPathComponent(f).path); return "\(f) \((a?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0) \(a?[.size] ?? 0)" }.joined(separator: "|")
    }
    init(zip z: Zip) throws { try self.init { name, most in let d = try z.read(name); if let d, d.count > most { throw Flaw("“%@” passa de %@ MB.", name, most >> 20) }; return d } }

    /// Opens without following links and without reading past the limit.
    static func slurp(_ u: URL, _ most: Int, _ name: String) throws -> Data? {
        let f = open(u.path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK); guard f >= 0 else { if errno == ELOOP { throw Flaw("O tema tem um atalho no lugar de um arquivo (“%@”).", name) }; return nil }
        let h = FileHandle(fileDescriptor: f, closeOnDealloc: true); var s = stat()
        guard fstat(f, &s) == 0, s.st_mode & S_IFMT == S_IFREG else { throw Flaw("“%@” não é um arquivo comum.", name) }
        let d = s.st_size <= most ? try h.read(upToCount: most + 1) ?? Data() : nil; guard let d, d.count <= most else { throw Flaw("“%@” passa de %@ MB.", name, max(1, most >> 20)) }
        return d
    }

    var files: [String] { [Self.file] + images }
    var images: [String] { [wide, tall].compactMap { $0 }.flatMap { [$0.image] + ($0.mask.map { [$0] } ?? []) } }

    init(read: (String, Int) throws -> Data?) throws {
        guard let raw = try read(Self.file, 1 << 20) else { throw Flaw("Falta o arquivo theme.json.") }
        guard let any = try? JSONSerialization.jsonObject(with: raw), let j = any as? Info else { throw Flaw("O theme.json não é um JSON válido.") }
        let r = Reader(j, "")
        guard j["format"] as? String == Self.format else { throw Flaw("Isto não é um tema do Discko (“format” deveria ser “%@”).", Self.format) }
        let v = try r.number("version", 1...1e6); guard v == CGFloat(Self.version) else { throw Flaw("Este tema foi feito para uma versão mais nova do Discko. Atualize o app.") }
        id = try r.text("id", 64); guard Self.valid(id: id), j["id"] as? String == id else { throw Flaw("“%@” só pode ter letras minúsculas, números e hífens, de 3 a 64.", "id") }
        name = try r.text("name", 60); if let a = try r.object("author", need: false) { author = try a.text("name", 80, need: false); link = try a.text("link", 200, need: false) }
        if !link.isEmpty { guard let u = URLComponents(string: link), u.scheme == "https", u.host?.isEmpty == false else { throw Flaw("“%@” precisa ser um endereço https.", "author.link") } }
        license = try r.text("license", 60, need: false); source = try r.pick("source", ["", "ai", "photo", "drawing", "3d", "mixed"], "")
        mood = try r.pick("mood", ["day", "night", "rain"], "night"); weather = try r.pick("weather", ["none", "leaves", "rain"], "none")
        if let c = try r.object("colors", need: false) {
            if c.j["light"] != nil { light = try c.color("light", 0) }
            if c.j["lyrics"] != nil { ink = try c.color("lyrics", 0) }
            if let l = c.j["swatch"] { guard let l = l as? [Any], l.count == 2 else { throw Flaw("“%@” precisa ter %@ itens.", "colors.swatch", 2) }; swatch = try l.map { try Reader.color($0, "colors.swatch") } }
            if let w = try c.object("room", need: false) { room = (try w.color("room", 0), try w.color("light", light ?? 0xffa145), try w.number("strength", 0...1)) }
        }
        wide = try r.object("wide", need: false).map { try Layout($0, tall: false) }; tall = try r.object("tall", need: false).map { try Layout($0, tall: true) }
        guard wide != nil || tall != nil else { throw Flaw("O tema não tem nenhuma foto: falta “wide” ou “tall”.") }
        for l in [wide, tall].compactMap({ $0 }) {
            for (n, clear) in [(l.image, false)] + (l.mask.map { [($0, true)] } ?? []) {
                guard let d = try read(n, Zip.each) else { throw Flaw("Falta a imagem “%@”.", n) }
                let z = try Picture.check(d, n, clear: clear)
                guard abs(z.height / z.width / (l.H / l.W) - 1) < 0.02 else { throw Flaw("A imagem “%@” tem %@ por %@, e isso não combina com o “size” do tema.", n, Int(z.width), Int(z.height)) }
            }
        }
    }
    static func valid(id: String) -> Bool { id.wholeMatch(of: #/[a-z0-9][a-z0-9-]{2,63}/#) != nil }
    /// A file next to theme.json, with a name that works on any system.
    static func valid(file: String) -> Bool { file.wholeMatch(of: #/[a-z0-9][a-z0-9_-]{0,59}\.(webp|png|jpg|jpeg)/#) != nil && file.wholeMatch(of: #/(con|prn|aux|nul|com[0-9]|lpt[0-9])\..*/#) == nil }
}

/// Reads a JSON object and complains by field name.
struct Reader {
    let j: Info, at: String
    init(_ j: Info, _ at: String) { self.j = j; self.at = at }
    private func name(_ k: String) -> String { at.isEmpty ? k : "\(at).\(k)" }
    func text(_ k: String, _ most: Int, need: Bool = true) throws -> String {
        guard let v = j[k] else { if need { throw Flaw("Falta “%@” no theme.json.", name(k)) }; return "" }
        guard let s = v as? String else { throw Flaw("“%@” precisa ser um texto.", name(k)) }
        // no line breaks, control characters or marks that flip the reading direction
        let t = String(String.UnicodeScalarView(s.unicodeScalars.filter { !CharacterSet.controlCharacters.contains($0) && !CharacterSet.newlines.contains($0) })).trimmingCharacters(in: .whitespaces)
        guard t.count <= most, t.utf8.count <= most * 8 else { throw Flaw("“%@” passa de %@ letras.", name(k), most) }
        if need, t.isEmpty { throw Flaw("Falta “%@” no theme.json.", name(k)) }; return t
    }
    func pick(_ k: String, _ of: [String], _ no: String) throws -> String {
        guard j[k] != nil else { return no }; let t = try text(k, 40, need: false)
        guard of.contains(t) else { throw Flaw("“%@” só aceita: %@.", name(k), of.filter { !$0.isEmpty }.joined(separator: ", ")) }; return t
    }
    func object(_ k: String, need: Bool = true) throws -> Reader? {
        guard let v = j[k], !(v is NSNull) else { if need { throw Flaw("Falta “%@” no theme.json.", name(k)) }; return nil }
        guard let o = v as? Info else { throw Flaw("“%@” está no formato errado.", name(k)) }; return Reader(o, name(k))
    }
    func flag(_ k: String, _ no: Bool) throws -> Bool {
        guard let v = j[k] else { return no }; guard let n = v as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() else { throw Flaw("“%@” precisa ser true ou false.", name(k)) }; return n.boolValue
    }
    static func number(_ v: Any?, _ name: String) throws -> CGFloat {
        guard let n = v as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), n.doubleValue.isFinite, abs(n.doubleValue) < 1e6 else { throw Flaw("“%@” precisa ser um número.", name) }; return n.doubleValue
    }
    func number(_ k: String, _ range: ClosedRange<CGFloat>) throws -> CGFloat {
        guard j[k] != nil else { throw Flaw("Falta “%@” no theme.json.", name(k)) }
        let n = try Self.number(j[k], name(k)); guard range.contains(n) else { throw Flaw("“%@” precisa ficar entre %@ e %@.", name(k), Self.say(range.lowerBound), Self.say(range.upperBound)) }; return n
    }
    static func say(_ v: CGFloat) -> String { v == v.rounded() ? "\(Int(v))" : "\((v * 1000).rounded() / 1000)" }
    /// List of `n` numbers.
    static func list(_ v: Any?, _ n: Int, _ name: String) throws -> [CGFloat] {
        guard let l = v as? [Any], l.count == n else { throw Flaw("“%@” precisa ter %@ itens.", name, n) }; return try l.map { try number($0, name) }
    }
    static func color(_ v: Any?, _ name: String) throws -> Int {
        guard let s = v as? String, s.wholeMatch(of: #/#[0-9a-fA-F]{6}/#) != nil else { throw Flaw("“%@” precisa ser uma cor como #ffa145.", name) }; return Int(s.dropFirst(), radix: 16)!
    }
    func color(_ k: String, _ no: Int) throws -> Int { j[k] == nil ? no : try Self.color(j[k], name(k)) }
}

extension Layout {
    init(_ r: Reader, tall t: Bool) throws {
        tall = t; image = try r.text("image", 64)
        if let f = try r.object("front", need: false), f.j["mask"] != nil { mask = try f.text("mask", 64) }
        for f in [image] + (mask.map { [$0] } ?? []) where !Pack.valid(file: f) { throw Flaw("“%@” não serve como nome de imagem: use letras minúsculas, números, - e _, com .jpg, .png ou .webp, sem pastas nem endereços.", f) }
        let at = r.at, size = try Reader.list(r.j["size"], 2, "\(at).size"), w = size[0], h = size[1]
        guard w >= 100, h >= 100, t ? h > w && h <= w * 3.6 : w >= h && w <= h * 3.6 else { throw Flaw("“%@” não tem o formato de uma foto %@.", "\(at).size", tr(t ? "em pé" : "deitada")) }
        let z = (t ? 1530 : 2720) / w, W: CGFloat = t ? 1530 : 2720; H = h * z
        let box = CGRect(x: 0, y: 0, width: W, height: H).insetBy(dx: -W * 0.1, dy: -H * 0.1)
        func point(_ v: Any?, _ n: String) throws -> CGPoint {
            let l = try Reader.list(v, 2, n), p = CGPoint(x: l[0] * z, y: l[1] * z); guard box.contains(p) else { throw Flaw("“%@” fica fora da foto.", n) }; return p
        }
        func corners(_ v: Any?, _ n: String) throws -> [CGPoint] {
            guard let l = v as? [Any], l.count == 4 else { throw Flaw("“%@” precisa ter %@ itens.", n, 4) }
            let q = try l.map { try point($0, n) }; guard Quad.fits(q) else { throw Flaw("Os cantos de “%@” precisam formar um quadro, nesta ordem: em cima à esquerda, em cima à direita, embaixo à direita, embaixo à esquerda.", n) }; return q
        }
        let d = try r.object("record")!, c = try point(d.j["center"], "\(d.at).center")
        disc = Disc(cx: c.x, cy: c.y, a: try d.number("width", 0...1e5) * z, b: try d.number("depth", 0...1e5) * z, d: try d.number("skew", -1e5...1e5) * z, k: try d.number("perspective", -0.05...0.4), e: try d.number("rise", 0...1e5) * z, k2: try d.number("riseShrink", 0...0.4),
                    painted: try d.flag("painted", false))
        guard disc.a >= W * 0.02, disc.a <= W * 0.45, disc.b >= disc.a * 0.03, disc.b <= disc.a * 2, abs(disc.d) <= disc.a, disc.e <= disc.a * 2 else { throw Flaw("O disco (“%@”) está pequeno, grande ou torto demais para esta foto.", d.at) }
        if let p = d.j["pin"] { let l = try Reader.list(p, 4, "\(d.at).pin").map { $0 * z }; guard l[2] > l[0], l[3] > l[1], l[2] - l[0] < disc.a * 0.3, l[3] - l[1] < disc.a * 0.5, box.contains(CGPoint(x: l[0], y: l[1])) else { throw Flaw("“%@” está no formato errado.", "\(d.at).pin") }; disc.pin = CGRect(x: l[0], y: l[1], width: l[2] - l[0], height: l[3] - l[1]) }
        if let a = try r.object("arm", need: false) {
            let p = try point(a.j["base"], "\(a.at).base"); arm = p; post = try a.flag("painted", false)
            guard disc.reaches(p) else { throw Flaw("O braço (“%@”) está perto ou longe demais do disco: ele não alcançaria a música.", a.at) }
        }
        if r.j["light"] != nil { light = try point(r.j["light"], "\(at).light") }
        let s = try r.object("cover")!; sleeve = try corners(s.j["corners"], "\(s.at).corners"); blank = try s.flag("blank", true)
        if let l = s.j["cut"] {
            guard let l = l as? [Any], l.count <= 400 else { throw Flaw("“%@” está no formato errado.", "\(s.at).cut") }
            for (i, x) in l.enumerated() {
                let n = "\(s.at).cut[\(i)]"; guard let x = x as? [Any], let k = x.first as? String, let count = ["M": 2, "L": 2, "Q": 4][k], i > 0 || k == "M" else { throw Flaw("“%@” está no formato errado.", n) }
                let v = try Reader.list(Array(x.dropFirst()), count, n).map { $0 * z }; guard v.allSatisfy({ abs($0) < 6000 }) else { throw Flaw("“%@” fica fora da foto.", n) }
                cut.append(count == 2 ? Stroke(kind: Character(k), to: CGPoint(x: v[0], y: v[1])) : Stroke(kind: "Q", to: CGPoint(x: v[2], y: v[3]), by: CGPoint(x: v[0], y: v[1])))
            }
        }
        if let s = try r.object("shelf", need: false) {
            guard let l = s.j["covers"] as? [Any], l.count <= 8 else { throw Flaw("“%@” aceita até %@ itens.", "\(s.at).covers", 8) }
            shelf = try l.enumerated().map { try corners($0.element, "\(s.at).covers[\($0.offset)]") }; shelfBlank = try s.flag("blank", true); float = try s.flag("float", false)
        }
        if r.j["lyrics"] != nil {
            let l = try Reader.list(r.j["lyrics"], 4, "\(at).lyrics").map { $0 * z }, b = CGRect(x: l[0], y: l[1], width: l[2], height: l[3])
            guard l[2] >= 120, l[3] >= 60, box.contains(b) else { throw Flaw("“%@” é pequeno demais ou fica fora da foto.", "\(at).lyrics") }; lyrics = b
        }
        if let f = try r.object("front", need: false), let l = f.j["paths"] {
            guard let l = l as? [Any], l.count <= 12 else { throw Flaw("“%@” aceita até %@ itens.", "\(f.at).paths", 12) }
            front = try l.enumerated().map { i, x in guard let x = x as? [Any], (3...300).contains(x.count) else { throw Flaw("“%@” precisa ter de 3 a 300 pontos.", "\(f.at).paths[\(i)]") }; return try x.map { try point($0, "\(f.at).paths[\(i)]") } }
        }
    }
}

// MARK: - Images

enum Picture {
    static let side = 8192, area = 34_000_000, types = ["public.jpeg", "public.png", "org.webmproject.webp"]
    /// Reads only the header: a giant image is refused before taking up memory.
    static func check(_ d: Data, _ name: String, clear: Bool = false) throws -> CGSize {
        guard let s = CGImageSourceCreateWithData(d as CFData, [kCGImageSourceShouldCache: false] as CFDictionary), let t = CGImageSourceGetType(s) as String?, types.contains(t) else { throw Flaw("“%@” não é uma imagem JPG, PNG ou WebP.", name) }
        guard CGImageSourceGetCount(s) <= 1 else { throw Flaw("“%@” é uma animação. O tema precisa de uma imagem parada.", name) }
        guard let z = size(s) else { throw Flaw("“%@” está corrompido.", name) }
        guard Int(z.width) <= side, Int(z.height) <= side, Int(z.width * z.height) <= area else { throw Flaw("“%@” é grande demais: %@ por %@ pixels. O limite é %@ milhões de pixels.", name, Int(z.width), Int(z.height), area / 1_000_000) }
        guard min(z.width, z.height) >= 480 else { throw Flaw("“%@” é pequena demais: %@ por %@ pixels. O lado menor precisa de pelo menos 480.", name, Int(z.width), Int(z.height)) }
        if clear { guard (CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? Info)?[kCGImagePropertyHasAlpha as String] as? Bool == true else { throw Flaw("“%@” precisa ter fundo transparente: só o que fica na frente aparece pintado.", name) } }
        // a file cut in half has a good header: open it small to see if it reaches the end
        guard decode(s, max: 64) != nil, CGImageSourceGetStatusAtIndex(s, 0) == .statusComplete else { throw Flaw("“%@” está corrompido.", name) }
        return z
    }
    static func size(_ s: CGImageSource) -> CGSize? {
        guard let p = CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? Info, let w = p[kCGImagePropertyPixelWidth as String] as? Int, let h = p[kCGImagePropertyPixelHeight as String] as? Int, w > 0, h > 0 else { return nil }
        return CGSize(width: w, height: h)
    }
    /// The file may have changed after the check: the size is looked at again.
    static func open(_ u: URL) -> CGImage? {
        guard let s = CGImageSourceCreateWithURL(u as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary), let z = size(s), Int(z.width) <= side, Int(z.height) <= side, Int(z.width * z.height) <= area else { return nil }
        return CGImageSourceCreateImageAtIndex(s, 0, [kCGImageSourceShouldCache: false] as CFDictionary)
    }
    /// Any photo the Mac can open becomes a JPG of up to 3840 pixels, with no location, date or camera hidden in it.
    static func bring(_ d: Data) throws -> Data {
        guard let s = CGImageSourceCreateWithData(d as CFData, [kCGImageSourceShouldCache: false] as CFDictionary), let z = size(s) else { throw Flaw("Não consegui abrir essa imagem.") }
        guard z.width * z.height <= 120_000_000 else { throw Flaw("Essa imagem é grande demais.") }
        guard min(z.width, z.height) >= 480 else { throw Flaw("“%@” é pequena demais: %@ por %@ pixels. O lado menor precisa de pelo menos 480.", tr("A foto"), Int(z.width), Int(z.height)) }
        guard let i = decode(s, max: 3840), let flat = bitmap(i.width, i.height, { c in c.setFillColor(rgba(0, 0, 0)); c.fill(CGRect(x: 0, y: 0, width: i.width, height: i.height)); c.put(i, CGRect(x: 0, y: 0, width: i.width, height: i.height)) }) else { throw Flaw("Não consegui abrir essa imagem.") }
        return try jpeg(flat)
    }
    static func jpeg(_ i: CGImage) throws -> Data {
        let out = NSMutableData()
        guard let to = CGImageDestinationCreateWithData(out, "public.jpeg" as CFString, 1, nil) else { throw Flaw("Não consegui gravar a imagem.") }
        CGImageDestinationAddImage(to, i, [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary)
        guard CGImageDestinationFinalize(to) else { throw Flaw("Não consegui gravar a imagem.") }
        return out as Data
    }
}

// MARK: - Writing

extension Pack {
    var json: Data {
        // the number comes out as a person would write it (299.3), and goes back exactly the same
        func n(_ v: CGFloat) -> Any { NSDecimalNumber(string: "\(Double(v))", locale: Locale(identifier: "en_US_POSIX")) }
        func p(_ v: CGPoint) -> Any { [n(v.x), n(v.y)] }
        func c(_ v: Int) -> String { String(format: "#%06x", v) }
        func layout(_ l: Layout) -> Info {
            let d = l.disc
            var r: Info = ["center": [n(d.cx), n(d.cy)], "width": n(d.a), "depth": n(d.b), "skew": n(d.d), "perspective": n(d.k), "rise": n(d.e), "riseShrink": n(d.k2), "painted": d.painted]
            if let p = d.pin { r["pin"] = [n(p.minX), n(p.minY), n(p.maxX), n(p.maxY)] }
            var s: Info = ["corners": l.sleeve.map(p), "blank": l.blank]
            if !l.cut.isEmpty { s["cut"] = l.cut.map { x -> [Any] in [String(x.kind)] + (x.kind == "Q" ? [n(x.by.x), n(x.by.y)] : []) + [n(x.to.x), n(x.to.y)] } }
            var o: Info = ["image": l.image, "size": [n(l.W), n(l.H)], "record": r, "cover": s]
            if let a = l.arm { o["arm"] = ["base": p(a), "painted": l.post] as Info }
            if let x = l.light { o["light"] = p(x) }
            if !l.shelf.isEmpty { var s: Info = ["covers": l.shelf.map { $0.map(p) }, "blank": l.shelfBlank]; if l.float { s["float"] = true }; o["shelf"] = s }
            if let b = l.lyrics { o["lyrics"] = [n(b.minX), n(b.minY), n(b.width), n(b.height)] }
            if !l.front.isEmpty || l.mask != nil { var f: Info = [:]; if !l.front.isEmpty { f["paths"] = l.front.map { $0.map(p) } }; if let m = l.mask { f["mask"] = m }; o["front"] = f }
            return o
        }
        var colors: Info = ["swatch": swatch.map(c)]
        if let light { colors["light"] = c(light) }
        if let ink { colors["lyrics"] = c(ink) }
        if let r = room { colors["room"] = ["room": c(r.room), "light": c(r.light), "strength": n(r.strength)] as Info }
        var o: Info = ["format": Self.format, "version": Self.version, "id": id, "name": name, "mood": mood, "weather": weather, "colors": colors]
        if !author.isEmpty { o["author"] = link.isEmpty ? ["name": author] : ["name": author, "link": link] }
        if !license.isEmpty { o["license"] = license }; if !source.isEmpty { o["source"] = source }
        if let wide { o["wide"] = layout(wide) }; if let tall { o["tall"] = layout(tall) }
        let text = String(decoding: try! JSONSerialization.data(withJSONObject: o, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]), as: UTF8.self)
        // one point per line, so it's a pleasure to read and to compare versions
        return Data(text.replacing(#/\[\n([^\[\]{}]*)\n\s*\]/#) { "[" + $0.1.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.joined(separator: " ") + "]" }.utf8)
    }
    /// The whole theme in a single file. theme.json is written again: only what Discko understood goes in.
    func bundle(_ read: (String) throws -> Data) throws -> [(String, Data)] {
        var seen = Set<String>(); return [(Self.file, json)] + (try images.filter { seen.insert($0).inserted }.map { ($0, try read($0)) })
    }
    /// Swaps the folder at once: if something fails midway, the old one is still there.
    static func write(_ files: [(String, Data)], to u: URL) throws {
        let fm = FileManager.default, dir = u.deletingLastPathComponent(), new = dir.appendingPathComponent(".novo-\(UUID().uuidString)")
        try fm.createDirectory(at: new, withIntermediateDirectories: true); defer { try? fm.removeItem(at: new) }
        for (n, d) in files { try d.write(to: new.appendingPathComponent(n)) }
        if fm.fileExists(atPath: u.path) { _ = try fm.replaceItemAt(u, withItemAt: new) } else { try fm.moveItem(at: new, to: u) }
    }
}
