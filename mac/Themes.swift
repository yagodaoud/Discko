import AppKit

// MARK: - Themes: one of the photos, with or without a color wash

/// Two colors: the ambience's and the light's.
struct Palette: Equatable {
    var room, light: NSColor, strength: CGFloat = 0.72

    init(_ room: Int, _ light: Int, _ strength: CGFloat = 0.72) {
        self.room = NSColor(cgColor: hex(room))!; self.light = NSColor(cgColor: hex(light))!; self.strength = strength
    }

    /// Colors that rule the cover. A black and white cover leaves the room almost colorless.
    init(cover: CGImage) {
        self.init(0x8a8a90, 0xd8d4cc, 0.8)
        let n = 40, bins = 24
        var px = [UInt8](repeating: 0, count: n * n * 4)
        guard let c = CGContext(data: &px, width: n, height: n, bitsPerComponent: 8, bytesPerRow: n * 4, space: sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
        c.interpolationQuality = .medium; c.draw(cover, in: CGRect(x: 0, y: 0, width: n, height: n))
        var w = [CGFloat](repeating: 0, count: bins), sat = w, dx = w, dy = w
        for i in 0..<n * n {
            let r = CGFloat(px[i * 4]) / 255, g = CGFloat(px[i * 4 + 1]) / 255, b = CGFloat(px[i * 4 + 2]) / 255, v = max(r, g, b), d = v - min(r, g, b)
            guard v > 0.1, d / v > 0.16 else { continue }
            var h = v == r ? (g - b) / d : v == g ? 2 + (b - r) / d : 4 + (r - g) / d
            if h < 0 { h += 6 }
            let k = min(bins - 1, Int(h / 6 * CGFloat(bins))), m = d * (0.4 + v)
            w[k] += m; sat[k] += m * d / v; dx[k] += m * cos(h * .pi / 3); dy[k] += m * sin(h * .pi / 3)
        }
        guard w.reduce(0, +) / CGFloat(n * n) > 0.012 else { return }
        let near = w.indices.map { w[$0] + 0.6 * (w[($0 + 1) % bins] + w[($0 + bins - 1) % bins]) }
        func hue(_ k: Int) -> CGFloat { let a = atan2(dy[k], dx[k]) / (2 * .pi); return a < 0 ? a + 1 : a }
        func peak(_ ok: (Int) -> Bool) -> Int? { w.indices.filter { w[$0] > 0 && ok($0) }.max { near[$0] < near[$1] } }
        guard let a = peak({ _ in true }) else { return }
        func gap(_ k: Int) -> Int { let d = abs(k - a); return min(d, bins - d) }
        // the second color is worth more the more it contrasts with the first
        let b = w.indices.filter { w[$0] > 0 && gap($0) >= 3 && near[$0] > near[a] * 0.08 }.max { near[$0] * CGFloat(gap($0)) < near[$1] * CGFloat(gap($1)) }
        let s = sat[a] / w[a], h = hue(a), h2 = b.map(hue) ?? (h + 0.015).truncatingRemainder(dividingBy: 1), s2 = b.map { sat[$0] / w[$0] } ?? s
        room = NSColor(colorSpace: .sRGB, hue: h, saturation: min(0.8, max(0.28, s)), brightness: 0.72, alpha: 1)
        light = NSColor(colorSpace: .sRGB, hue: h2, saturation: min(0.7, max(0.28, s2)), brightness: 1, alpha: 1)
        strength = 0.72
    }

    /// Changes the color and keeps the photo's light. The covers' paper is left out: a cover doesn't change color.
    func scaled(_ tint: Int) -> Palette { var p = self; p.strength = min(1, strength * CGFloat(tint) / 70); return p }
    func wash(_ c: CGContext, _ size: CGSize, lamp: CGPoint, keep: CGPath) {
        let all = CGRect(origin: .zero, size: size)
        c.saveGState(); c.addRect(all); c.addPath(keep); c.clip(using: .evenOdd)
        let r = max(size.width, size.height)
        func spread(_ a: CGFloat) {
            c.drawRadialGradient(gradient([(0, light.withAlphaComponent(a).cgColor), (0.22, light.withAlphaComponent(a).cgColor), (0.62, room.withAlphaComponent(a).cgColor), (1, room.withAlphaComponent(a).cgColor)]),
                                 startCenter: lamp, startRadius: 0, endCenter: lamp, endRadius: r * 0.95, options: .drawsAfterEndLocation)
        }
        c.setBlendMode(.color); spread(strength)
        c.setBlendMode(.softLight); spread(0.42 * strength)
        c.restoreGState()
    }
}

/// Personal taste, in percentages, saved in Settings.
struct Taste: Equatable {
    var crackle = 50, tint = 70, dark = 86, title = true, decor = Decor()
    init() {}
    init(_ p: UserDefaults) {
        crackle = p.object(forKey: "chiadoVolume") as? Int ?? crackle; tint = p.object(forKey: "forcaCor") as? Int ?? tint
        dark = p.object(forKey: "escuro") as? Int ?? dark; title = !p.bool(forKey: "semTitulo"); decor = Decor(p)
    }
}

/// Room details that apply to any theme. Empty, zero and "auto" are the photo as it is.
struct Decor: Equatable {
    var deck = "", wood = "", air = "auto", bright = 0, warm = 0
    static let keys = ["toca", "madeira", "clima", "luzAbajur", "tomAbajur"]
    init() {}
    init(_ p: UserDefaults) {
        deck = p.string(forKey: "toca") ?? deck; wood = p.string(forKey: "madeira") ?? wood; air = p.string(forKey: "clima") ?? air
        bright = min(100, max(-100, p.integer(forKey: "luzAbajur"))); warm = min(100, max(-100, p.integer(forKey: "tomAbajur")))
    }
    /// What changes in the photo. The weather goes on top of it.
    var paint: Decor { var d = self; d.air = "auto"; return d }
    var plain: Bool { paint == Decor() }
}

/// Finish: how much of the original color leaves and by how much the rest is multiplied.
struct Finish {
    let id, title: String, gray: Float, tint: (Float, Float, Float), swatch: Int
    /// New paint over the turntable's wine red, whose mean brightness is `base`.
    private static func ink(_ id: String, _ title: String, _ c: Int, _ base: Float, _ swatch: Int) -> Finish {
        Finish(id: id, title: title, gray: 1, tint: (Float(c >> 16 & 255) / 255 / base, Float(c >> 8 & 255) / 255 / base, Float(c & 255) / 255 / base), swatch: swatch)
    }
    static let decks = [Finish(id: "", title: "Vinho", gray: 0, tint: (1, 1, 1), swatch: 0x7a2320), ink("verde", "Verde", 0x33473c, 0.21, 0x3f6b57), ink("azul", "Azul", 0x2f3b50, 0.21, 0x40598a), ink("preto", "Preto", 0x1d1b1b, 0.19, 0x1d1b1b)]
    static let woods = [Finish(id: "", title: "Carvalho", gray: 0, tint: (1, 1, 1), swatch: 0xb98a5c), Finish(id: "clara", title: "Freixo", gray: 0.5, tint: (1.08, 1.10, 1.16), swatch: 0xd6c8b4),
                        Finish(id: "nogueira", title: "Nogueira", gray: 0.22, tint: (0.57, 0.47, 0.40), swatch: 0x6b452c), Finish(id: "ebano", title: "Ébano", gray: 0.55, tint: (0.27, 0.26, 0.27), swatch: 0x2c2827)]
    static func of(_ id: String, _ all: [Finish]) -> Finish? { id.isEmpty ? nil : all.first { $0.id == id } }
}

/// A photo of the room, portrait and landscape (tall-<id>.webp and wide-<id>.webp), and everything that changes with it.
struct Room {
    /// `shade` darkens label and arm; `mask` says where the turntable (red), wood (green) and glass (blue) are; `pane` is a photo with a window.
    let id, air, mask: String, day, pane: Bool, shade: CGColor?
    static let all = [
        Room(id: "morning", air: "folhas", mask: "morning", day: true, pane: false, shade: nil),
        Room(id: "night", air: "nada", mask: "morning", day: false, pane: false, shade: rgba(30, 14, 4, 0.36)),
        Room(id: "rain", air: "chuva", mask: "morning", day: false, pane: false, shade: rgba(8, 16, 24, 0.34)),
        Room(id: "golden", air: "poeira", mask: "golden", day: true, pane: false, shade: rgba(60, 24, 4, 0.14)),
        Room(id: "snow", air: "neve", mask: "snow", day: false, pane: true, shade: rgba(12, 14, 22, 0.30)),
        Room(id: "city", air: "nada", mask: "city", day: false, pane: true, shade: rgba(12, 9, 14, 0.36)),
    ]
    static func of(_ id: String) -> Room { all.first { $0.id == id } ?? all[1] }
}

struct Theme {
    let id, title, photo: String, palette: Palette?, swatch: [Int]
    var room: Room { Room.of(photo) }
    /// The automatic theme follows the hour: morning, golden late afternoon, night.
    static func now(_ hour: Int) -> String { (6..<16).contains(hour) ? "manha" : (16..<18).contains(hour) ? "dourada" : "noite" }
    /// "auto" follows the hour; "capa" takes the album's color.
    /// Outside theme: its own photos and positions.
    var pack: Pack? = nil
    static let all = [
        Theme(id: "auto", title: "Automático", photo: "night", palette: nil, swatch: [0xf3dfb8, 0x4a2c1a]),
        Theme(id: "capa", title: "Do álbum", photo: "night", palette: nil, swatch: [0xd8d4cc, 0x55555c]),
        Theme(id: "manha", title: "Manhã", photo: "morning", palette: nil, swatch: [0xfff3da, 0xd9b98a]),
        Theme(id: "noite", title: "Noite", photo: "night", palette: nil, swatch: [0xffb060, 0x3a2015]),
        Theme(id: "chuva", title: "Chuva", photo: "rain", palette: nil, swatch: [0x9fb6c4, 0x263640]),
        Theme(id: "dourada", title: "Hora dourada", photo: "golden", palette: nil, swatch: [0xffc98a, 0xb9693c]),
        Theme(id: "neve", title: "Neve", photo: "snow", palette: nil, swatch: [0xe6eef6, 0x5f7690]),
        Theme(id: "cidade", title: "Cidade", photo: "city", palette: nil, swatch: [0xf0b56a, 0x141a2c]),
        Theme(id: "entardecer", title: "Entardecer", photo: "night", palette: Palette(0xb0486e, 0xff9a4d, 0.62), swatch: [0xff9a4d, 0xb0486e]),
        Theme(id: "neon", title: "Neon", photo: "rain", palette: Palette(0x5a3fd6, 0xff4fc0, 0.8), swatch: [0xff4fc0, 0x5a3fd6]),
        Theme(id: "floresta", title: "Floresta", photo: "night", palette: Palette(0x3f7a52, 0xffc070, 0.62), swatch: [0xffc070, 0x3f7a52]),
    ]
    static func of(_ id: String) -> Theme { all.first { $0.id == id } ?? Craft.theme(id) ?? of("noite") }
}
