import AppKit

// MARK: - Temas: uma das três fotos, com ou sem banho de cor

/// Duas cores: a do ambiente e a da luz.
struct Palette: Equatable {
    var room, light: NSColor, strength: CGFloat = 0.72

    init(_ room: Int, _ light: Int, _ strength: CGFloat = 0.72) {
        self.room = NSColor(cgColor: hex(room))!; self.light = NSColor(cgColor: hex(light))!; self.strength = strength
    }

    /// Cores que mandam na capa. Capa em preto e branco deixa a sala quase sem cor.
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
        // a segunda cor vale mais quanto mais contrasta com a primeira
        let b = w.indices.filter { w[$0] > 0 && gap($0) >= 3 && near[$0] > near[a] * 0.08 }.max { near[$0] * CGFloat(gap($0)) < near[$1] * CGFloat(gap($1)) }
        let s = sat[a] / w[a], h = hue(a), h2 = b.map(hue) ?? (h + 0.015).truncatingRemainder(dividingBy: 1), s2 = b.map { sat[$0] / w[$0] } ?? s
        room = NSColor(colorSpace: .sRGB, hue: h, saturation: min(0.8, max(0.28, s)), brightness: 0.72, alpha: 1)
        light = NSColor(colorSpace: .sRGB, hue: h2, saturation: min(0.7, max(0.28, s2)), brightness: 1, alpha: 1)
        strength = 0.72
    }

    /// Troca a cor e mantém a luz da foto. O papel das capas fica de fora: capa não muda de cor.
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

/// Gosto pessoal, em porcentagem, guardado nos Ajustes.
struct Taste: Equatable {
    var crackle = 50, tint = 70, dark = 86, title = true
    init() {}
    init(_ p: UserDefaults) {
        crackle = p.object(forKey: "chiadoVolume") as? Int ?? crackle; tint = p.object(forKey: "forcaCor") as? Int ?? tint
        dark = p.object(forKey: "escuro") as? Int ?? dark; title = !p.bool(forKey: "semTitulo")
    }
}

struct Theme {
    let id, title, photo: String, palette: Palette?, swatch: [Int]
    /// Tema de fora: fotos e posições próprias.
    var pack: Pack? = nil
    /// "auto" escolhe manhã ou noite; "capa" recebe a cor do álbum.
    static let all = [
        Theme(id: "auto", title: "Automático", photo: "noite", palette: nil, swatch: [0xf3dfb8, 0x4a2c1a]),
        Theme(id: "capa", title: "Do álbum", photo: "noite", palette: nil, swatch: [0xd8d4cc, 0x55555c]),
        Theme(id: "manha", title: "Manhã", photo: "manha", palette: nil, swatch: [0xfff3da, 0xd9b98a]),
        Theme(id: "noite", title: "Noite", photo: "noite", palette: nil, swatch: [0xffb060, 0x3a2015]),
        Theme(id: "chuva", title: "Chuva", photo: "chuva", palette: nil, swatch: [0x9fb6c4, 0x263640]),
        Theme(id: "entardecer", title: "Entardecer", photo: "noite", palette: Palette(0xb0486e, 0xff9a4d, 0.62), swatch: [0xff9a4d, 0xb0486e]),
        Theme(id: "neon", title: "Neon", photo: "chuva", palette: Palette(0x5a3fd6, 0xff4fc0, 0.8), swatch: [0xff4fc0, 0x5a3fd6]),
        Theme(id: "floresta", title: "Floresta", photo: "noite", palette: Palette(0x3f7a52, 0xffc070, 0.62), swatch: [0xffc070, 0x3f7a52]),
    ]
    static func of(_ id: String) -> Theme { all.first { $0.id == id } ?? Craft.theme(id) ?? all[3] }
}
