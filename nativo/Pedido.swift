import AppKit

// MARK: - Pedidos prontos para gerar a foto em qualquer ferramenta de imagem. O app não chama nenhuma: só monta o texto.

/// As peças que o app entende numa foto.
enum Part: String, CaseIterable {
    case light, record, arm, cover, shelf, lyrics, front
    var title: String { ["light": "Luz", "record": "Disco", "arm": "Braço", "cover": "Capa", "shelf": "Prateleira", "lyrics": "Letra", "front": "Na frente"][rawValue]! }
    var icon: String { ["light": "lightbulb", "record": "record.circle", "arm": "line.diagonal", "cover": "square", "shelf": "square.grid.3x1.below.line.grid.1x2", "lyrics": "quote.bubble", "front": "leaf"][rawValue]! }
    var color: NSColor { NSColor(cgColor: hex(["light": 0xffb340, "record": 0xff5d5d, "arm": 0xc9c2b8, "cover": 0x5ac8fa, "shelf": 0x7ee081, "lyrics": 0xd59bff, "front": 0xff8ac4][rawValue]!))! }
    var needed: Bool { self == .record || self == .cover }
    var help: String { [
        "light": "Arraste até a lâmpada.", "record": "Encaixe na borda do vinil.", "arm": "Arraste até a base. O braço é do app.", "cover": "Um canto em cada ponta.",
        "shelf": "Arraste todas. Com Shift, uma só.", "lyrics": "Fica melhor numa parede lisa.", "front": "Contorne o que passa na frente do disco ou da capa.",
    ][rawValue]! }
}

struct Order {
    var idea = "", tall = false, count = 4, parts = Set(Part.allCases)

    /// Em inglês, que é onde essas ferramentas acertam mais. A ideia vai como a pessoa escreveu. As cores fortes são as marcas que o app procura na foto.
    var text: String {
        let idea = idea.trimmingCharacters(in: .whitespacesAndNewlines)
        var out = ["\(tall ? "Vertical 9:16" : "Landscape 16:9") photograph of a real place, in the style and mood of this idea: \(idea.isEmpty ? "a cozy listening corner at night" : idea)."]
        out.append("The attached image is a layout guide. Keep the position, size and perspective of its shapes exactly. Turn the grey shapes into real objects with real materials and light: dark box = record player, grey strip = shelf, orange circle = light source.")
        out.append("COLOR MARKERS, very important: the magenta, green and blue shapes stay in those exact flat colors, like chroma key props placed in a real room. Album cards are solid pure magenta #FF00FF from edge to edge, sides included. The record is one solid pure green #00FF00 disc, with no label and no grooves. The small post is solid pure blue #0000FF. Matte, evenly lit, sharp clean edges, no pattern, no reflections on them and no colored glow around them. Nothing else in the picture is magenta, pure green or pure blue.")
        out.append("Camera: straight at the back wall, level horizon, looking slightly down at the surface in front, normal lens, everything in focus.")
        for p in [Part.record, .arm, .cover, .shelf, .light, .lyrics, .front] where parts.contains(p) || p.needed { out.append(Self.say(p, tall: tall, count: count)) }
        out.append("No people, no text, no letters, no logos, no brands, no watermark, no border.")
        return out.joined(separator: "\n\n")
    }
    private static let numbers = ["", "one", "two", "three", "four", "five", "six", "seven", "eight"]
    /// O pedido de cada peça.
    static func say(_ p: Part, tall: Bool, count n: Int = 4) -> String {
        switch p {
        case .record: return "RECORD: a record player \(tall ? "in the lower third, left of center" : "in the lower left half"), on a table or any surface that suits the place. The flat green disc lies on it, seen as a wide ellipse. The whole disc is visible and nothing covers or touches it. The record player has NO tonearm, no needle and no arm of any kind."
        case .arm: return "TONEARM BASE: only a short round blue post stands on the record player, behind the disc to the right. Nothing is attached to it."
        case .cover: return "ALBUM COVER: one large magenta square card, twice as tall as the shelf cards, stands upright \(tall ? "behind the record player, to the right" : "to the right of the record player"), facing the camera with straight edges. Nothing in front of it."
        case .shelf: return "SHELF: above, \(n == 1 ? "one smaller magenta square card stands" : "\(numbers[max(1, min(8, n))]) identical smaller magenta square cards stand in a row") on a narrow shelf or ledge, with a gap between them, facing the camera with straight edges."
        case .light: return "LIGHT: one clear light source on the left side, visible in the picture, giving soft light to the scene. The cards stay well lit, not in deep shadow."
        case .lyrics: return "EMPTY SPACE: keep the area \(tall ? "between the shelf and the large card" : "in the middle, between the shelf and the record player,") calm and free of objects, with a plain surface behind it. It will hold text later, so leave it empty now."
        case .front: return "DETAILS: a few objects that tell the story of the place may sit near the bottom corners and edges. They never cover the disc, the post or the cards."
        }
    }
    /// Para consertar uma foto que já existe, numa ferramenta que edita imagens.
    static func fix(_ p: Part) -> String {
        let keep = "Edit this picture. Change only what I describe and keep everything else identical: same camera, same framing, same light, same objects. "
        switch p {
        case .record: return keep + "Paint the whole vinyl record as one solid flat pure green #00FF00 disc, label included, lying flat in the same position and perspective. Remove any tonearm that covers it."
        case .arm: return keep + "Remove the tonearm of the record player completely, with its needle and counterweight, and show the record and the surface that were behind it. Keep only a short round post where the arm was attached, painted solid pure blue #0000FF."
        case .cover: return keep + "Paint the large album cover solid flat pure magenta #FF00FF from edge to edge, same size, position and perspective."
        case .shelf: return keep + "Paint every small album cover on the shelf solid flat pure magenta #FF00FF from edge to edge, same size and position, with a gap between them."
        case .light: return keep + "Add one soft, visible light source on the left side that fits the place, and let it light the scene gently."
        case .lyrics: return keep + "Remove the objects and decoration from the middle of the back wall, leaving a calm plain surface."
        case .front: return keep + "Move any object that covers the record or the album cards to the bottom corners."
        }
    }
}

// MARK: - O molde: as formas nos lugares que o app espera

enum Guide {
    /// Os lugares da prateleira para qualquer quantidade: a fila fica no mesmo espaço, e as capas encolhem se não couberem.
    static func row(_ was: [[CGPoint]], _ n: Int) -> [[CGPoint]] {
        guard n != was.count, n > 0, let a = was.first, let b = was.last else { return n > 0 ? was : [] }
        let x0 = a[0].x, x1 = b[1].x, y = a[3].y, full = a[3].y - a[0].y, w = min(full * 1.07, (x1 - x0) / (CGFloat(n) + CGFloat(n - 1) * 0.13)), h = w / 1.07, step = n == 1 ? 0 : min(w * 1.13, (x1 - x0 - w) / CGFloat(n - 1))
        return (0..<n).map { Quad.of(CGRect(x: x1 - w - step * CGFloat(n - 1 - $0), y: y - h, width: w, height: h)) }
    }
    static func image(tall: Bool, count: Int = 4) -> CGImage? {
        let c = tall ? Camera.alta : .larga
        return bitmap(Int(c.W), Int(c.H)) { g in
            func fill(_ p: [CGPoint], _ v: Int) { g.setFillColor(hex(v)); g.path(p); g.fillPath() }
            func ring(_ r: CGFloat, _ h: CGFloat) -> [CGPoint] { (0..<120).map { let t = CGFloat($0) / 60 * .pi; return c.at(r * cos(t), r * sin(t), h) } }
            let floor: CGFloat = tall ? 1880 : 1190
            fill(Quad.of(CGRect(x: 0, y: 0, width: c.W, height: c.H)), 0x9a9a9a); fill(Quad.of(CGRect(x: 0, y: floor, width: c.W, height: c.H - floor)), 0x7c7c7c)
            let shelf = Self.row(c.shelf, count)
            if let a = shelf.first, let b = shelf.last { fill(Quad.of(CGRect(x: a[3].x - 45, y: a[3].y, width: b[2].x - a[3].x + 90, height: 34)), 0x5c5c5c) }
            for q in shelf + [c.sleeve] { fill(q, 0xff00ff) }
            // o toca-discos: uma caixa em perspectiva debaixo do disco
            let top = [c.at(-1.12, -1.1, -0.1), c.at(1.5, -1.1, -0.1), c.at(1.5, 1.25, -0.1), c.at(-1.12, 1.25, -0.1)], low = [c.at(-1.12, 1.25, -0.42), c.at(1.5, 1.25, -0.42)]
            fill([top[3], top[2], low[1], low[0]], 0x2c2c2c); fill(top, 0x404040)
            fill(ring(1, -0.02), 0x202020); fill(ring(1, 0), 0x00ff00)
            let h = c.hole; fill(Quad.of(CGRect(x: h.x - c.a * 0.095, y: h.y - c.a * 0.14, width: c.a * 0.19, height: c.a * 0.33)), 0x0000ff)
            let r = c.W * (tall ? 0.09 : 0.055); g.setFillColor(hex(0xff9a2e)); g.fillEllipse(in: CGRect(x: c.lamp.x - r, y: c.lamp.y - r, width: 2 * r, height: 2 * r))
        }
    }
}
