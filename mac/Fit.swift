import AppKit

// MARK: - Whole photo: laptop screens are squarer than 16:9, and the photo would lose its sides

extension Layout {
    /// The height that fits whole on MacBooks (1.54). On a 16:9 monitor only the extension is cut off, and the original photo shows.
    static let screen: CGFloat = 1770
    /// How much of the extension goes on top: the same math the room uses when cropping, so the monitor shows the photo as it was.
    static let above: CGFloat = 0.62
    var short: Bool { !tall && mask == nil && H < 1700 && H >= 1100 }
    mutating func shift(_ y: CGFloat) {
        func m(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x, y: p.y + y) }
        disc.cy += y; disc.pin = disc.pin?.offsetBy(dx: 0, dy: y); arm = arm.map(m); light = light.map(m); sleeve = sleeve.map(m); shelf = shelf.map { $0.map(m) }; lyrics = lyrics?.offsetBy(dx: 0, dy: y); front = front.map { $0.map(m) }
        cut = cut.map { Stroke(kind: $0.kind, to: m($0.to), by: $0.kind == "Q" ? m($0.by) : $0.by) }
    }
    /// Extends the top and bottom by stretching only the empty strip at the edge (ceiling, wall, tabletop). No piece changes shape.
    func whole(_ i: CGImage) -> (Layout, CGImage)? {
        guard short else { return nil }
        let k = CGFloat(i.width) / W, add = ((Self.screen - H) * Self.above * k).rounded(), under = ((Self.screen - H) * k).rounded() - add, w = CGFloat(i.width), h = CGFloat(i.height)
        let all = (shelf.flatMap { $0 } + sleeve + front.flatMap { $0 }).map(\.y) + (light.map { [$0.y - W * 0.04, $0.y + W * 0.04] } ?? []), low = max(all.max() ?? 0, disc.cy + disc.b)
        let top = (max(24, min(90, (all.min() ?? H) - 12)) * k).rounded(), end = (max(24, min(90, H - low - 12)) * k).rounded()
        guard let out = bitmap(i.width, i.height + Int(add + under), { g in
            g.interpolationQuality = .high
            // each strip overlaps its neighbor a little so the seam doesn't open
            for (y, n, to, tall) in [(0, top, 0, top + add), (h - end, end, h + add - end, end + under), (top, h - top - end, top + add, h - top - end)] as [(CGFloat, CGFloat, CGFloat, CGFloat)] {
                if let c = i.cropping(to: CGRect(x: 0, y: y, width: w, height: n)) { g.put(c, CGRect(x: 0, y: to, width: w, height: tall)) }
            }
        }) else { return nil }
        var l = self; l.H = CGFloat(out.height) / k; l.shift(add / k); return (l, out)
    }
}

// MARK: - Fine fitting: the person gets close and the app finds the edge in the photo

/// Brightness of the photo in a small copy. All math is in theme pixels.
struct Sense {
    private let w = 680, h: Int, z: CGFloat
    private var l: [Float], s: [Float]
    private let fine: Pixels?
    init?(_ i: CGImage, _ y: Layout) {
        z = 680 / y.W; fine = Pixels(i, y.W); h = max(1, Int((y.H * z).rounded())); let w = 680, h = h
        var px = [UInt8](repeating: 0, count: w * h * 4)
        guard let c = CGContext(data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        c.interpolationQuality = .high; c.draw(i, in: CGRect(x: 0, y: 0, width: w, height: h))
        l = (0..<w * h).map { (Float(px[$0 * 4]) * 0.3 + Float(px[$0 * 4 + 1]) * 0.59 + Float(px[$0 * 4 + 2]) * 0.11) / 255 }
        s = (0..<w * h).map { let a = px[($0 * 4)..<($0 * 4 + 3)], m = a.max()!; return m == 0 ? 0 : Float(m - a.min()!) / Float(m) }
    }
    private func at(_ p: CGPoint, _ v: [Float]) -> Float {
        let x = min(CGFloat(w) - 1.001, max(0, p.x * z - 0.5)), y = min(CGFloat(h) - 1.001, max(0, p.y * z - 0.5)), i = Int(x), j = Int(y), u = Float(x) - Float(i), t = Float(y) - Float(j), k = j * w + i, r = i + 1 < w ? 1 : 0, d = j + 1 < h ? w : 0
        return (v[k] * (1 - u) + v[k + r] * u) * (1 - t) + (v[k + d] * (1 - u) + v[k + d + r] * u) * t
    }
    private func light(_ p: CGPoint) -> Float { at(p, l) }

    /// Brightness, color and variation inside a frame (`from` and `to` go from 0 to 1 from the middle to the edge; above 1 is outside).
    private func look(_ q: [CGPoint], _ from: CGFloat, _ to: CGFloat) -> (l: Float, s: Float, dev: Float) {
        let f = Quad.warp(q); var a: [Float] = [], b: [Float] = []
        for i in 0..<24 { for j in 0..<24 {
            let u = (CGFloat(i) + 0.5) / 12 - 1, v = (CGFloat(j) + 0.5) / 12 - 1, m = max(abs(u), abs(v)) * to; if m < from { continue }
            let p = f(CGPoint(x: (u * to + 1) / 2, y: (v * to + 1) / 2)); a.append(light(p)); b.append(at(p, s))
        } }
        let m = a.reduce(0, +) / Float(a.count); return (m, b.reduce(0, +) / Float(b.count), (a.reduce(0) { $0 + ($1 - m) * ($1 - m) } / Float(a.count)).squareRoot())
    }
    /// Is there smooth, bright, colorless paper here?
    func paper(_ q: [CGPoint]) -> Bool { let i = look(q, 0, 0.85), o = look(q, 1.08, 1.2); return i.l > 0.3 && i.s < 0.32 && i.dev < 0.1 && i.l - o.l > 0.06 }
    /// Is there a vinyl here? Dark around, light on the label.
    func vinyl(_ d: Disc) -> Bool {
        func ring(_ r: CGFloat) -> Float { (0..<48).reduce(0) { let t = CGFloat($1) / 24 * .pi; return $0 + light(d.at(r * cos(t), r * sin(t))) } / 48 }
        let dark = (ring(0.6) + ring(0.75) + ring(0.88)) / 3; return dark < 0.24 && ring(0.2) - dark > 0.12
    }

    /// Takes each side of the frame to the strongest edge nearby, and the corners end up where the sides cross.
    func snap(_ q: [CGPoint]) -> [CGPoint]? {
        let c = CGPoint(x: q.map(\.x).reduce(0, +) / 4, y: q.map(\.y).reduce(0, +) / 4), size = Quad.size(q), reach = min(size.width, size.height) * 0.16, sign: Float = look(q, 0, 0.6).l >= look(q, 1.15, 1.35).l ? 1 : -1
        var sides: [(CGPoint, CGPoint)] = []
        for i in 0..<4 {
            let a = q[i], b = q[(i + 1) % 4], len = hypot(b.x - a.x, b.y - a.y); var n = CGPoint(x: (b.y - a.y) / len, y: -(b.x - a.x) / len)
            if (a.x - c.x) * n.x + (a.y - c.y) * n.y < 0 { n = CGPoint(x: -n.x, y: -n.y) } // outwards
            func score(_ u: CGFloat, _ v: CGFloat) -> Float {
                var sum: Float = 0
                for j in 0..<22 {
                    let t = 0.12 + 0.76 * CGFloat(j) / 21, o = u + (v - u) * t, p = CGPoint(x: a.x + (b.x - a.x) * t + n.x * o, y: a.y + (b.y - a.y) * t + n.y * o), e = 1.3 / z
                    sum += min(0.35, max(0, sign * (light(CGPoint(x: p.x - n.x * e, y: p.y - n.y * e)) - light(CGPoint(x: p.x + n.x * e, y: p.y + n.y * e)))))
                }
                return sum / 22 - Float(abs((u + v) / 2) / reach) * 0.012 // tie: stay close to where the person put it
            }
            var best = (s: score(0, 0), u: CGFloat(0), v: CGFloat(0)), step = reach / 12
            for u in stride(from: -reach, through: reach, by: step) { for v in stride(from: max(-reach, u - reach * 0.5), through: min(reach, u + reach * 0.5), by: step) { let s = score(u, v); if s > best.s { best = (s, u, v) } } }
            for _ in 0..<5 { step /= 2; let m = best; for x in -2...2 { for y in -2...2 { let u = m.u + CGFloat(x) * step, v = m.v + CGFloat(y) * step, s = score(u, v); if s > best.s { best = (s, u, v) } } } }
            guard best.s > 0.03 else { return nil }
            sides.append((CGPoint(x: a.x + n.x * best.u, y: a.y + n.y * best.u), CGPoint(x: b.x + n.x * best.v, y: b.y + n.y * best.v)))
        }
        func cross(_ s: (CGPoint, CGPoint), _ t: (CGPoint, CGPoint)) -> CGPoint? {
            let a = CGPoint(x: s.1.x - s.0.x, y: s.1.y - s.0.y), b = CGPoint(x: t.1.x - t.0.x, y: t.1.y - t.0.y), d = a.x * b.y - a.y * b.x; guard abs(d) > 1 else { return nil }
            let k = ((t.0.x - s.0.x) * b.y - (t.0.y - s.0.y) * b.x) / d; return CGPoint(x: s.0.x + a.x * k, y: s.0.y + a.y * k)
        }
        var out = (0..<4).compactMap { cross(sides[($0 + 3) % 4], sides[$0]) }; guard Quad.fits(out) else { return nil }
        // a cover is square: if only the height is off, something hides the bottom, and it stays where the person put it
        let new = Quad.size(out); if abs(new.height / new.width - 1) > 0.06, abs(size.height / new.width - 1) < 0.1 {
            sides[2] = (q[2], q[3]); out = (0..<4).compactMap { cross(sides[($0 + 3) % 4], sides[$0]) }; guard Quad.fits(out) else { return nil }
        }
        return fine?.hug(out) ?? out.enumerated().map { i, p in CGPoint(x: p.x + (i == 0 || i == 3 ? -2 : 2), y: p.y + (i < 2 ? -2 : 2)) } // no sharp edge, a hair beyond
    }

    /// Adjusts the record's outline: looks for the ring where the dark of the vinyl ends.
    func snap(_ o: Oval) -> Oval? {
        func score(_ o: Oval) -> Float {
            guard o.w > 20, o.low.y > 6 else { return -1 }
            var sum: Float = 0; let e = 1.6 / z / o.w
            for i in 0..<96 {
                let t = CGFloat(i) / 48 * .pi, x = o.w * cos(t) + o.low.x * sin(t), y = o.low.y * sin(t), g = 1.4 / z / max(1, hypot(x, y)) + e * 0.3
                sum += min(0.22, max(-0.05, light(CGPoint(x: o.c.x + x * (1 + g), y: o.c.y + y * (1 + g))) - light(CGPoint(x: o.c.x + x * (1 - g), y: o.c.y + y * (1 - g)))))
            }
            return sum / 96
        }
        var best = o, top = score(o)
        for scale in [0.09, 0.05] as [CGFloat] { var step = o.w * scale // two passes: far and near
            while step > 0.25 {
                var better = false
                for (x, y, w, u, v) in [(1, 0, 0, 0, 0), (0, 1, 0, 0, 0), (0, 0, 1, 0, 0), (0, 0, 0, 1, 0), (0, 0, 0, 0, 1), (1, 0, 1, 0, 0), (1, 0, -1, 0, 0), (0, 1, 0, 0, 1), (0, 1, 0, 0, -1)] as [(CGFloat, CGFloat, CGFloat, CGFloat, CGFloat)] { for d in [-step, step] {
                    let f = o.low.y / o.w, n = Oval(c: CGPoint(x: best.c.x + x * d, y: best.c.y + y * d * f), w: best.w + w * d, low: CGPoint(x: best.low.x + u * d, y: best.low.y + v * d * f)), s = score(n)
                    if s > top + 1e-5 { best = n; top = s; better = true }
                } }
                if !better { step /= 1.6 }
            }
        }
        return top > 0.02 && abs(best.w - o.w) < o.w * 0.3 && hypot(best.c.x - o.c.x, best.c.y - o.c.y) < o.w * 0.3 ? best : nil
    }
    /// The pin: the middle of the light label, which tells the perspective. nil if it can't be seen.
    func pin(_ o: Oval) -> CGFloat? {
        var best: (Float, CGFloat)?
        for i in 0...30 {
            let k = CGFloat(i) / 100, d = Disc(o, k: k, in: CGSize(width: 1, height: 1)) // only the plane matters here
            func ring(_ r: CGFloat) -> [Float] { (0..<40).map { let t = CGFloat($0) / 20 * .pi; return light(d.at(r * cos(t), r * sin(t))) } }
            // in the right perspective the whole edge of the label falls on the same radius
            for r in stride(from: CGFloat(0.27), through: 0.4, by: 0.01) { let s = zip(ring(r - 0.025), ring(r + 0.025)).reduce(Float(0)) { $0 + min(0.3, $1.0 - $1.1) } / 40; if s > (best?.0 ?? 0.08) { best = (s, k) } }
        }
        return best?.1
    }
}

extension Layout {
    /// The guide's positions on a photo of any proportion.
    static func fresh(_ size: CGSize) -> Layout {
        let t = size.height > size.width; var l = Layout(t ? .tall : .wide, image: t ? "tall.jpg" : "wide.jpg")
        let H = (l.W * size.height / size.width * 100).rounded() / 100, s = min(1, H / l.H), dx = l.W * (1 - s) / 2, dy = (H - l.H * s) * 0.62
        l = l.moved { CGPoint(x: $0.x * s + dx, y: $0.y * s + dy) }; l.disc.a *= s; l.disc.b *= s; l.disc.d *= s; l.disc.e *= s; l.disc.pin = nil; l.H = H; l.crop(); return l
    }
    /// Every point run through a function.
    func moved(_ f: (CGPoint) -> CGPoint) -> Layout {
        var l = self; let c = f(CGPoint(x: disc.cx, y: disc.cy)); l.disc.cx = c.x; l.disc.cy = c.y; l.arm = arm.map(f); l.light = light.map(f); l.sleeve = sleeve.map(f); l.shelf = shelf.map { $0.map(f) }; l.front = front.map { $0.map(f) }
        l.lyrics = lyrics.map { let a = f($0.origin), b = f(CGPoint(x: $0.maxX, y: $0.maxY)); return CGRect(x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y) }; return l
    }
    /// Looks at the photo and tells what it already has; the app paints what's missing. Where there is paper or vinyl, it snaps.
    mutating func sense(_ i: CGImage) {
        guard let s = Sense(i, self) else { return }
        if let q = s.snap(sleeve), s.paper(q) { sleeve = q; blank = true } else { blank = s.paper(sleeve) }
        let near = shelf.map { s.snap($0) ?? $0 }, papers = near.filter(s.paper).count
        if !shelf.isEmpty { shelfBlank = papers * 2 > shelf.count; if shelfBlank { shelf = near } }
        if s.vinyl(disc) { disc.painted = false; fit(s) } else { disc.painted = true; post = true }
        crop()
    }
    /// Snaps the record to the edge of the vinyl and brings the arm along.
    mutating func fit(_ s: Sense) { guard let o = s.snap(disc.oval) else { return }; turn(Disc(o, k: s.pin(o), in: size, painted: disc.painted)) }
    /// Changes the record and keeps the arm's base in the same place relative to it.
    mutating func turn(_ d: Disc) { let p = arm.map { [disc] in disc.plane($0) }; disc = d; if let p { arm = d.pull(d.at(p.x, p.y, Arm.h)) } }
    /// The same things reading the theme requires.
    var sane: Bool {
        let b = CGRect(origin: .zero, size: size).insetBy(dx: -W * 0.1, dy: -H * 0.1), d = disc
        return (shelf + [sleeve]).allSatisfy { Quad.fits($0) && $0.allSatisfy(b.contains) } && front.allSatisfy { $0.count >= 3 && $0.allSatisfy(b.contains) } && (light.map(b.contains) ?? true) && (arm.map { b.contains($0) && d.reaches($0) } ?? true)
            && (lyrics.map { $0.width >= 120 && $0.height >= 60 && b.contains($0) } ?? true) && b.contains(CGPoint(x: d.cx, y: d.cy)) && d.a >= W * 0.02 && d.a <= W * 0.45 && d.b >= d.a * 0.03 && d.b <= d.a * 2 && abs(d.d) <= d.a && (0...0.4).contains(d.k2) && (-0.05...0.4).contains(d.k)
    }
    /// Two decimals are enough, and theme.json stays readable.
    var tidy: Layout {
        func r(_ v: CGFloat, _ n: CGFloat = 100) -> CGFloat { (v * n).rounded() / n }
        var l = moved { CGPoint(x: r($0.x), y: r($0.y)) }; l.disc.a = r(disc.a); l.disc.b = r(disc.b); l.disc.d = r(disc.d); l.disc.e = r(disc.e); l.disc.k = r(disc.k, 1e4); l.disc.k2 = r(disc.k2, 1e4); return l
    }
}
