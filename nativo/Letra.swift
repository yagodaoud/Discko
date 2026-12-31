import AppKit

// MARK: - Letra sincronizada

struct Verse: Equatable { let at: Double, text: String }

/// Primeiro a letra que o Spotifast já baixou; senão, busca no LRCLIB (aberto, sem conta), que só recebe música, artista e duração, e só com a letra ligada.
final class Lyrics {
    private var kept: [String: [Verse]] = [:], order: [String] = []
    private let net: URLSession = {
        let c = URLSessionConfiguration.ephemeral; c.urlCache = nil; c.timeoutIntervalForRequest = 20; c.httpAdditionalHeaders = ["User-Agent": "Discko"]; return URLSession(configuration: c)
    }()

    /// nil: falhou a rede. Lista vazia: não existe letra sincronizada.
    func get(_ key: String, id: String?, title: String, artist: String, seconds: Double, cut: Bool = false, _ done: @escaping ([Verse]?) -> Void) {
        if let v = kept[key] { return done(v) }
        if let v = id.flatMap(Self.stored) { keep(v); return done(v) }
        let t = Self.plain(title), names = artist.components(separatedBy: ", ")
        var tries = [(t, artist)]; if names.count > 1 { tries += names.prefix(3).map { (t, $0) } }
        func next() {
            guard !tries.isEmpty else { keep([]); return done([]) }
            let (t, a) = tries.removeFirst()
            var c = URLComponents(string: "https://lrclib.net/api/search")!
            c.queryItems = [.init(name: "track_name", value: t), .init(name: "artist_name", value: a)]
            c.percentEncodedQuery = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
            net.dataTask(with: c.url!) { d, r, _ in
                let rows = (r as? HTTPURLResponse)?.statusCode == 200 ? d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [Info] } : nil
                let best = rows.map { Self.best($0, seconds, cut: cut) }
                DispatchQueue.main.async {
                    guard let best else { return done(nil) }
                    if best.isEmpty { next() } else { keep(best); done(best) }
                }
            }.resume()
        }
        func keep(_ v: [Verse]) {
            if kept.updateValue(v, forKey: key) == nil { order.append(key) }
            if order.count > 20 { kept[order.removeFirst()] = nil }
        }
        next()
    }
    static func stored(_ id: String) -> [Verse]? {
        guard id.wholeMatch(of: #/[A-Za-z0-9]+/#) != nil else { return nil }
        let f = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("me.paolino.spotifast/lyrics/spotify-v2-\(id).json")
        guard let d = try? Data(contentsOf: f), let rows = ((try? JSONSerialization.jsonObject(with: d) as? Info)?["found"] as? Info)?["lines"] as? [Info] else { return nil }
        let v = rows.compactMap { r in (r["at_ms"] as? Double).map { Verse(at: $0, text: String((r["text"] as? String ?? "").trimmingCharacters(in: .whitespaces).prefix(160))) } }.sorted { $0.at < $1.at }
        return v.count > 2 && v.last!.at > 0 ? v : nil // sem tempos não dá para acompanhar
    }
    /// A gravação de duração mais parecida: outra versão sairia fora do tempo.
    /// O DJ toca as músicas encurtadas: aí vale a gravação inteira, na duração que mais aparece.
    static func best(_ rows: [Info], _ seconds: Double, cut: Bool = false) -> [Verse] {
        let same = close(rows, seconds); guard cut, same.isEmpty else { return same }
        let whole = rows.compactMap { r in (r["duration"] as? Double).flatMap { d in d - seconds > 3 && d - seconds < 60 && r["syncedLyrics"] is String ? d.rounded() : nil } }
        let votes = Dictionary(whole.map { ($0, 1) }, uniquingKeysWith: +)
        return votes.max { ($0.value, -$0.key) < ($1.value, -$1.key) }.map { close(rows, $0.key) } ?? []
    }
    private static func close(_ rows: [Info], _ seconds: Double) -> [Verse] {
        rows.compactMap { r -> (Double, [Verse])? in
            guard let l = r["syncedLyrics"] as? String, let d = r["duration"] as? Double, abs(d - seconds) <= 3 else { return nil }
            let v = parse(l); return v.count > 2 ? (abs(d - seconds), v) : nil
        }.min { $0.0 < $1.0 }?.1 ?? []
    }
    static func parse(_ lrc: String) -> [Verse] {
        var out: [Verse] = []
        for line in lrc.components(separatedBy: .newlines) {
            var rest = Substring(line), stamps: [Double] = []
            while let m = rest.prefixMatch(of: #/\s*\[(\d+):(\d+(?:\.\d+)?)\]/#) { stamps.append((Double(m.1)! * 60 + Double(m.2)!) * 1000); rest = rest[m.range.upperBound...] }
            let text = String(rest).replacing(#/<\d+:\d+(\.\d+)?>/#, with: "").trimmingCharacters(in: .whitespaces)
            for s in stamps { out.append(Verse(at: s, text: String(text.prefix(160)))) }
        }
        return out.sorted { $0.at < $1.at }
    }
    /// "Música - Remastered 2011 (feat. Fulano)" → "Música"
    static func plain(_ t: String) -> String {
        let s = t.replacing(#/(?i)\s+[\(\[](feat|ft|with|remaster(ed)?|live|deluxe|bonus|from)\b[^\)\]]*[\)\]]/#, with: "").replacing(#/(?i)\s+-\s+[^-]*(remaster(ed)?|live|version|edit|mix|mono|stereo|from)\b.*$/#, with: "")
        return s.isEmpty ? t : s
    }
}

/// Versos na parede: o atual aceso, o anterior e os próximos apagados. Só trabalha na troca de verso.
final class Wall: CALayer {
    private var rows: [Int: Still] = [:], heights: [Int: CGFloat] = [:], verses: [Verse] = [], index = -2
    private var ink = rgba(255, 244, 228), halo = rgba(255, 170, 80), sc: CGFloat = 2, size: CGFloat = 24
    /// Quanto se vê do próximo verso e dos outros.
    private var faint: (Float, Float) = (0.42, 0.24)
    override func action(forKey event: String) -> CAAction? { nil }

    func dress(ink: CGColor, halo: CGColor, size: CGFloat, scale: CGFloat, faint: (Float, Float)) { self.faint = faint; self.ink = ink; self.halo = halo; self.size = size; sc = scale; redo() }
    func set(_ v: [Verse]) { guard v != verses else { return }; verses = v; index = -2; clear() }
    /// Verso debaixo do ponto (nas coordenadas desta camada); só os que aparecem.
    func verse(at p: CGPoint) -> Int? {
        rows.first { k, l in
            guard l.opacity > 0, verses.indices.contains(k), let h = heights[k] else { return false }
            let s = l.affineTransform().a; return CGRect(x: -10, y: l.position.y - size * 0.2, width: bounds.width * s + 20, height: h * s + size * 0.4).contains(p)
        }?.key
    }
    func time(_ k: Int) -> Double? { verses.indices.contains(k) ? verses[k].at : nil }
    /// O verso debaixo do mouse acende um pouco.
    var hot: Int? {
        didSet {
            guard hot != oldValue else { return }
            for k in [oldValue, hot] { if let k, k != index, let l = rows[k], l.opacity > 0 {
                let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = l.presentation()?.opacity ?? l.opacity; a.duration = 0.18; l.opacity = k == hot ? 0.8 : k == index + 1 ? faint.0 : faint.1; l.add(a, forKey: "opacity")
            } }
        }
    }
    private func clear() { hot = nil; rows.values.forEach { $0.removeFromSuperlayer() }; rows = [:]; heights = [:] }
    private func redo() { clear(); let i = index; index = -2; show(i, animated: false) }

    /// -1: ainda não começou.
    func show(_ i: Int, animated: Bool) {
        guard i != index, !verses.isEmpty, i >= -1, i < verses.count, bounds.width > 1 else { return }
        let near = abs(i - index) == 1 && animated; hot = nil; index = i
        let want = Set((i - 1...i + 2).filter(verses.indices.contains))
        for k in want where rows[k] == nil { make(k) }
        // o verso atual fica no meio; os outros se empilham em volta
        var y: [Int: CGFloat] = [:]; let gap = size * 0.5, c = bounds.height * 0.46
        let top = c - (heights[i] ?? 0) / 2
        y[i] = top; var down = top + (heights[i] ?? 0) + gap
        for k in [i + 1, i + 2] { if let h = heights[k] { y[k] = down; down += h * 0.78 + gap } }
        if let h = heights[i - 1] { y[i - 1] = top - gap - h * 0.78 }
        for (k, l) in rows {
            let keep = want.contains(k), s: CGFloat = k == i ? 1 : 0.78
            let to = CGPoint(x: 0, y: y[k] ?? l.position.y - size), fits = k <= i || (y[k] ?? 0) + (heights[k] ?? 0) * 0.78 <= bounds.height + 1
            let op: Float = !keep || !fits ? 0 : k == i ? 1 : k == i + 1 ? faint.0 : faint.1
            if near {
                let was = l.presentation() ?? l, fresh = l.opacity == 0
                for (path, from) in [("position.y", fresh ? to.y + size * 0.6 : was.position.y), ("transform", was.transform), ("opacity", was.opacity)] as [(String, Any)] {
                    let a = CABasicAnimation(keyPath: path); a.fromValue = path == "transform" ? NSValue(caTransform3D: from as! CATransform3D) : from
                    a.duration = 0.55; a.timingFunction = .init(controlPoints: 0.25, 0.8, 0.3, 1); l.add(a, forKey: path)
                }
            }
            l.position = to; l.setAffineTransform(CGAffineTransform(scaleX: s, y: s)); l.opacity = op
            if !keep {
                rows[k] = nil; heights[k] = nil
                if near { DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { l.removeFromSuperlayer() } } else { l.removeFromSuperlayer() }
            }
        }
    }
    private func make(_ k: Int) {
        let p = NSMutableParagraphStyle(); p.lineHeightMultiple = 0.98
        let t = verses[k].text.isEmpty ? "♪" : verses[k].text, m = size * 0.9 // folga para a sombra terminar antes da borda
        let s = NSAttributedString(string: t, attributes: [.font: NSFont.systemFont(ofSize: size, weight: .semibold), .foregroundColor: NSColor(cgColor: ink)!, .paragraphStyle: p, .kern: -0.012 * size])
        let o: NSString.DrawingOptions = [.usesLineFragmentOrigin, .truncatesLastVisibleLine]
        let h = min(ceil(s.boundingRect(with: CGSize(width: bounds.width, height: 1e4), options: o).height), ceil(size * 2.6)), box = CGSize(width: bounds.width + 2 * m, height: h + 2 * m)
        let l = Still(); l.anchorPoint = CGPoint(x: m / box.width, y: m / box.height); l.bounds = CGRect(origin: .zero, size: box); l.opacity = 0
        l.contents = sheet(Int(box.width * sc), Int(box.height * sc)) { c in
            c.scaleBy(x: self.sc, y: self.sc)
            if self.halo.alpha > 0 { c.setShadow(offset: .zero, blur: self.size * 0.4 * self.sc, color: self.halo) }
            let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true)
            s.draw(with: CGRect(x: m, y: m, width: self.bounds.width, height: h), options: o); NSGraphicsContext.current = old
        }
        rows[k] = l; heights[k] = h; addSublayer(l)
    }
}
