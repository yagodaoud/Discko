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
        "light": "Arraste até o centro da lâmpada ou da janela. O brilho da sala respira a partir daqui.",
        "record": "Encaixe o contorno na borda do vinil: puxe os lados, o alto e a base. Depois ponha o ponto do meio em cima do pino.",
        "arm": "Arraste até a base do braço. O app desenha o braço, que acompanha a música.",
        "cover": "Leve os quatro cantos até o papel branco. Aqui entra a capa do disco que está tocando.",
        "shelf": "Um quadro para cada disco: recentes, playlists ou a fila. O da direita é o mais recente ou o próximo.",
        "lyrics": "Escolha um pedaço liso de parede. A letra da música aparece aqui.",
        "front": "Contorne o que passa na frente do disco ou da capa, como uma planta. Clique para marcar os pontos e volte ao primeiro para fechar.",
    ][rawValue]! }
}

struct Order {
    var idea = "", tall = false, guide = true, count = 4, parts = Set(Part.allCases)

    /// Em inglês, que é onde essas ferramentas acertam mais. A ideia vai como a pessoa escreveu.
    var text: String {
        let idea = idea.trimmingCharacters(in: .whitespacesAndNewlines), n = tall ? min(3, count) : count
        var out = ["\(tall ? "Vertical 9:16" : "Landscape 16:9") photograph of a real place, in the style and mood of this idea: \(idea.isEmpty ? "a cozy listening corner at night" : idea)."]
        if guide { out.append("The attached image is a layout guide. Keep the position, size and perspective of its shapes exactly, and turn each flat shape into a real object with real materials and light: black ellipse = vinyl record, white squares = blank square cards, orange circle = light source, dark box = record player. Do not keep the flat colors, outlines or grey background of the guide.") }
        out.append("Camera: straight at the back wall, level horizon, looking slightly down at the surface in front, normal lens, everything in focus.")
        out.append(Self.say(.record, tall: tall))
        for p in [Part.arm, .cover, .shelf, .light, .lyrics, .front] where parts.contains(p) || p.needed { out.append(Self.say(p, tall: tall, count: n)) }
        out.append("No people, no text, no letters, no logos, no brands, no watermark, no border.")
        return out.joined(separator: "\n\n")
    }
    private static let numbers = ["", "one", "two", "three", "four", "five", "six", "seven", "eight"]
    /// O pedido de cada peça.
    static func say(_ p: Part, tall: Bool, count n: Int = 4) -> String {
        switch p {
        case .record: return "RECORD: a record player \(tall ? "in the lower third, left of center" : "in the lower left half"), on a table or any surface that suits the place. A black vinyl record lies flat on it, seen as a wide ellipse, with a plain cream label and a small metal pin in the center. The whole record is visible and nothing covers or touches it. The record player has no tonearm."
        case .arm: return "TONEARM BASE: only a short round metal post stands on the record player, behind the record to the right. No arm, no rod, no needle attached to it."
        case .cover: return "ALBUM COVER: one large blank white square card, almost as tall as the record is wide, stands upright \(tall ? "behind the record player, to the right" : "to the right of the record player"), facing the camera with straight edges. Completely blank matte paper, evenly lit, no print, no folds."
        case .shelf: return "SHELF: above, \(n == 1 ? "one smaller blank white square card stands" : "\(numbers[max(1, min(8, n))]) identical smaller blank white square cards stand in a row") on a narrow shelf or ledge, with a gap between them, facing the camera with straight edges. All blank matte paper."
        case .light: return "LIGHT: one clear light source on the left side, visible in the picture, giving soft light to the scene. The white cards must stay readable, not in deep shadow and not blown out."
        case .lyrics: return "EMPTY SPACE: keep the area \(tall ? "between the shelf and the large card" : "in the middle, between the shelf and the record player,") calm and free of objects, with a plain surface behind it. It will hold text later, so leave it empty now."
        case .front: return "DETAILS: a few objects that tell the story of the place may sit near the bottom corners and edges. They never cover the record, the post or the cards."
        }
    }
    /// Para consertar uma foto que já existe, numa ferramenta que edita imagens.
    static func fix(_ p: Part) -> String {
        let keep = "Edit this picture. Change only what I describe and keep everything else identical: same camera, same framing, same light, same objects. "
        switch p {
        case .record: return keep + "Put a black vinyl record with a plain cream label and a small metal center pin on the record player, lying flat and fully visible, in the correct perspective. Remove any tonearm that covers it."
        case .arm: return keep + "Remove the tonearm of the record player completely, leaving the whole record visible. Keep only a short round metal post where the arm was attached."
        case .cover: return keep + "Replace the large album cover with a completely blank matte white square card of the same size, position and perspective, receiving the same light and shadows."
        case .shelf: return keep + "Replace every small album cover on the shelf with a completely blank matte white square card of the same size and position, with a gap between them."
        case .light: return keep + "Add one soft, visible light source on the left side that fits the place, and let it light the scene gently."
        case .lyrics: return keep + "Remove the objects and decoration from the middle of the back wall, leaving a calm plain surface."
        case .front: return keep + "Move any object that covers the record or the white cards to the bottom corners."
        }
    }
}

// MARK: - O molde: as formas nos lugares que o app espera

enum Guide {
    static func image(tall: Bool, count: Int = 4) -> CGImage? {
        let c = tall ? Camera.alta : .larga
        return bitmap(Int(c.W), Int(c.H)) { g in
            func fill(_ p: [CGPoint], _ v: Int) { g.setFillColor(hex(v)); g.path(p); g.fillPath() }
            func ring(_ r: CGFloat, _ h: CGFloat) -> [CGPoint] { (0..<120).map { let t = CGFloat($0) / 60 * .pi; return c.at(r * cos(t), r * sin(t), h) } }
            let floor: CGFloat = tall ? 1880 : 1190
            fill(Quad.of(CGRect(x: 0, y: 0, width: c.W, height: c.H)), 0x9a9a9a); fill(Quad.of(CGRect(x: 0, y: floor, width: c.W, height: c.H - floor)), 0x7c7c7c)
            let shelf = tall ? c.shelf : Array(c.shelf.prefix(max(0, min(4, count))))
            if let a = shelf.first, let b = shelf.last { fill(Quad.of(CGRect(x: a[3].x - 45, y: a[3].y, width: b[2].x - a[3].x + 90, height: 34)), 0x5c5c5c) }
            for q in shelf + [c.sleeve] { fill(q, 0xffffff) }
            // o toca-discos: uma caixa em perspectiva debaixo do disco
            let top = [c.at(-1.12, -1.1, -0.1), c.at(1.5, -1.1, -0.1), c.at(1.5, 1.25, -0.1), c.at(-1.12, 1.25, -0.1)], low = [c.at(-1.12, 1.25, -0.42), c.at(1.5, 1.25, -0.42)]
            fill([top[3], top[2], low[1], low[0]], 0x2c2c2c); fill(top, 0x404040)
            fill(ring(1, -0.02), 0xb0863c); fill(ring(1, 0), 0x080808); fill(ring(0.34, 0), 0xeee2c8); fill(ring(0.03, 0.02), 0x808080)
            let h = c.hole; fill(Quad.of(CGRect(x: h.x - c.a * 0.095, y: h.y - c.a * 0.14, width: c.a * 0.19, height: c.a * 0.33)), 0xc8c8c8)
            let r = c.W * (tall ? 0.09 : 0.055); g.setFillColor(hex(0xff9a2e)); g.fillEllipse(in: CGRect(x: c.lamp.x - r, y: c.lamp.y - r, width: 2 * r, height: 2 * r))
        }
    }
}
