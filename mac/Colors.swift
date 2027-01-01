import AppKit

// MARK: - Color-coded pieces: the photo comes with pink covers, a green record and a blue base, and the app finds each one by color

/// The whole photo as floats from 0 to 1, to find edges at sub-pixel precision. All math is in theme pixels.
final class Pixels {
    let w: Int, h: Int, z: CGFloat
    var px: [UInt8]
    init?(_ i: CGImage, _ W: CGFloat, most: Int = 3840) {
        let k = min(1, CGFloat(most) / CGFloat(max(i.width, i.height))); w = max(2, Int(CGFloat(i.width) * k)); h = max(2, Int(CGFloat(i.height) * k)); z = CGFloat(w) / W; let w = w, h = h
        px = [UInt8](repeating: 255, count: w * h * 4)
        guard let c = CGContext(data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: sRGB, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        c.interpolationQuality = .high; c.draw(i, in: CGRect(x: 0, y: 0, width: w, height: h))
    }
    var image: CGImage? { px.withUnsafeMutableBytes { CGContext(data: $0.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: sRGB, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)?.makeImage() } }

    /// How bright a point is, or how close to the marker color.
    enum Kind { case light, card, record, post }
    func value(_ k: Int, _ kind: Kind) -> CGFloat {
        let r = CGFloat(px[k]), g = CGFloat(px[k + 1]), b = CGFloat(px[k + 2])
        switch kind { case .light: return (r * 0.3 + g * 0.59 + b * 0.11) / 255; case .card: return max(0, min(r, b) - g) / 255; case .record: return max(0, g - max(r, b)) / 255; case .post: return max(0, b - max(r, g)) / 255 }
    }
    /// Color strong enough to be a marker: plants, sky and neon light stay out.
    func keyed(_ k: Int, _ kind: Kind) -> Bool { let m = CGFloat(max(px[k], px[k + 1], px[k + 2])) / 255; return m > 0.18 && value(k, kind) > m * 0.36 }
    func at(_ p: CGPoint, _ kind: Kind) -> CGFloat {
        let x = min(CGFloat(w) - 1.001, max(0, p.x * z - 0.5)), y = min(CGFloat(h) - 1.001, max(0, p.y * z - 0.5)), i = Int(x), j = Int(y), u = x - CGFloat(i), v = y - CGFloat(j), k = (j * w + i) * 4, d = w * 4
        return (value(k, kind) * (1 - u) + value(k + 4, kind) * u) * (1 - v) + (value(k + d, kind) * (1 - u) + value(k + d + 4, kind) * u) * v
    }

    /// Snaps each side of the frame to the exact end of the paper, including its lit edge. `reach`: how far to look, in theme pixels.
    func hug(_ q: [CGPoint], _ kind: Kind = .light, reach: CGFloat = 14) -> [CGPoint]? {
        let c = CGPoint(x: q.map(\.x).reduce(0, +) / 4, y: q.map(\.y).reduce(0, +) / 4); var sides: [Line] = []
        for i in 0..<4 {
            let a = q[i], b = q[(i + 1) % 4], len = hypot(b.x - a.x, b.y - a.y); guard len > 20 else { return nil }
            var n = CGPoint(x: (b.y - a.y) / len, y: -(b.x - a.x) / len); if (a.x - c.x) * n.x + (a.y - c.y) * n.y < 0 { n = CGPoint(x: -n.x, y: -n.y) }
            var found: [CGPoint] = []
            for j in 0..<70 {
                let t = 0.06 + 0.88 * CGFloat(j) / 69, m = CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t)
                func v(_ o: CGFloat) -> CGFloat { at(CGPoint(x: m.x + n.x * o, y: m.y + n.y * o), kind) }
                let inside = (v(-reach * 1.5) + v(-reach * 1.2) + v(-reach)) / 3, outside = (v(reach) + v(reach * 1.25) + v(reach * 1.5)) / 3; guard abs(inside - outside) > 0.07 else { continue }
                let half = (inside + outside) / 2, s: CGFloat = inside > outside ? 1 : -1; var o = -reach, last: CGFloat?
                while o < reach { if (v(o) - half) * s > 0 { last = o } else if let l = last, o - l > 3 { break }; o += 0.5 }
                if let last, last < reach - 1 { found.append(CGPoint(x: m.x + n.x * last, y: m.y + n.y * last)) }
            }
            guard found.count >= 14, let l = Line(found, 1.6) else { return nil }; sides.append(l)
        }
        // a hair beyond: the photo's soft edge must not show
        var out: [CGPoint] = []; let more = max(2.4, 1.8 / z) * 1.42
        for i in 0..<4 { guard let p = sides[(i + 3) % 4].cross(sides[i]) else { return nil }; let l = hypot(p.x - c.x, p.y - c.y); out.append(CGPoint(x: p.x + (p.x - c.x) / l * more, y: p.y + (p.y - c.y) / l * more)) }
        return Quad.fits(out) && zip(out, q).allSatisfy { hypot($0.x - $1.x, $0.y - $1.y) < reach * 2.2 } ? out : nil
    }
}

/// A line through most of the points: whatever stands in front of the edge doesn't bend it.
struct Line {
    var p: CGPoint, d: CGPoint
    init?(_ pts: [CGPoint], _ near: CGFloat) {
        guard pts.count >= 6 else { return nil }
        let few = stride(from: 0, to: pts.count, by: max(1, pts.count / 36)).map { pts[$0] }; var best: (n: Int, p: CGPoint, d: CGPoint)?
        for i in few.indices { for j in few.indices where j > i + 2 {
            let l = hypot(few[j].x - few[i].x, few[j].y - few[i].y); guard l > 4 else { continue }; let d = CGPoint(x: (few[j].x - few[i].x) / l, y: (few[j].y - few[i].y) / l)
            let n = few.filter { abs(($0.x - few[i].x) * d.y - ($0.y - few[i].y) * d.x) < near }.count; if n > (best?.n ?? 0) { best = (n, few[i], d) }
        } }
        guard let b = best else { return nil }
        let l = pts.filter { abs(($0.x - b.p.x) * b.d.y - ($0.y - b.p.y) * b.d.x) < near * 1.2 }, n = CGFloat(l.count); guard l.count >= 5 else { return nil }
        let mx = l.map(\.x).reduce(0, +) / n, my = l.map(\.y).reduce(0, +) / n; var xx: CGFloat = 0, xy: CGFloat = 0, yy: CGFloat = 0
        for q in l { xx += (q.x - mx) * (q.x - mx); xy += (q.x - mx) * (q.y - my); yy += (q.y - my) * (q.y - my) }
        let t = atan2(2 * xy, xx - yy) / 2; p = CGPoint(x: mx, y: my); d = CGPoint(x: cos(t), y: sin(t))
    }
    func cross(_ o: Line) -> CGPoint? { let k = d.x * o.d.y - d.y * o.d.x; guard abs(k) > 0.05 else { return nil }; let t = ((o.p.x - p.x) * o.d.y - (o.p.y - p.y) * o.d.x) / k; return CGPoint(x: p.x + d.x * t, y: p.y + d.y * t) }
}

/// What the colors revealed, and the photo already without them: white paper and dark vinyl in their place.
struct Keyed {
    var cover: [CGPoint]?, shelf: [[CGPoint]] = [], record: Oval?, post: CGRect?, image: CGImage?
    /// Whatever passes in front of the cover, found by the piece missing from its pink.
    var cut: [Layout.Stroke] = []

    /// A blob of color, by the outermost points of each row and column, in theme pixels.
    private struct Spot { var area = 0, top: [CGPoint] = [], bottom: [CGPoint] = [], left: [CGPoint] = [], right: [CGPoint] = [], box = CGRect.zero }
    private static func spots(_ s: Pixels, _ kind: Pixels.Kind, least: Int) -> [Spot] {
        let w = s.w, h = s.h; var on = [Bool](repeating: false, count: w * h), out: [Spot] = [], stack: [Int] = []
        for k in 0..<w * h { on[k] = s.keyed(k * 4, kind) }
        for start in 0..<w * h where on[start] {
            var n = 0, lo = [Int: Int](), hi = [Int: Int](), le = [Int: Int](), ri = [Int: Int](); on[start] = false; stack = [start]
            while let k = stack.popLast() {
                let x = k % w, y = k / w; n += 1; lo[x] = min(lo[x] ?? y, y); hi[x] = max(hi[x] ?? y, y); le[y] = min(le[y] ?? x, x); ri[y] = max(ri[y] ?? x, x)
                if x > 0, on[k - 1] { on[k - 1] = false; stack.append(k - 1) }; if x < w - 1, on[k + 1] { on[k + 1] = false; stack.append(k + 1) }
                if y > 0, on[k - w] { on[k - w] = false; stack.append(k - w) }; if y < h - 1, on[k + w] { on[k + w] = false; stack.append(k + w) }
            }
            guard n >= least else { continue }
            let z = s.z; func pts(_ d: [Int: Int], _ f: (Int, Int) -> CGPoint) -> [CGPoint] { d.sorted { $0.key < $1.key }.map { f($0.key, $0.value) } }
            var p = Spot(); p.area = n
            p.top = pts(lo) { CGPoint(x: (CGFloat($0) + 0.5) / z, y: CGFloat($1) / z) }; p.bottom = pts(hi) { CGPoint(x: (CGFloat($0) + 0.5) / z, y: CGFloat($1 + 1) / z) }
            p.left = pts(le) { CGPoint(x: CGFloat($1) / z, y: (CGFloat($0) + 0.5) / z) }; p.right = pts(ri) { CGPoint(x: CGFloat($1 + 1) / z, y: (CGFloat($0) + 0.5) / z) }
            p.box = Quad.box(p.top + p.bottom + p.left + p.right); out.append(p)
        }
        return out
    }
    private static func quad(_ p: Spot, _ z: CGFloat) -> [CGPoint]? {
        func mid(_ l: [CGPoint]) -> [CGPoint] { let n = l.count / 12; return Array(l.dropFirst(n).dropLast(n)) }
        guard let t = Line(mid(p.top), 2 / z), let r = Line(mid(p.right), 2 / z), let b = Line(mid(p.bottom), 2 / z), let l = Line(mid(p.left), 2 / z), let a = l.cross(t), let c = t.cross(r), let d = r.cross(b), let e = b.cross(l) else { return nil }
        let q = [a, c, d, e]; guard Quad.fits(q) else { return nil }
        let size = Quad.size(q), full = (0..<4).reduce(CGFloat(0)) { let u = q[$1], v = q[($1 + 1) % 4]; return $0 + (u.x * v.y - v.x * u.y) / 2 }, fill = CGFloat(p.area) / z / z / full
        return fill > 0.72 && fill < 1.12 && (0.6...1.7).contains(size.width / size.height) ? q : nil
    }
    /// The ellipse through the blob's outline. An arm drawn on top vanishes among the outliers.
    private static func oval(_ p: Spot) -> Oval? {
        let o = CGPoint(x: p.box.midX, y: p.box.midY), s = p.box.width / 2; var pts = (p.top + p.bottom + p.left + p.right).map { CGPoint(x: ($0.x - o.x) / s, y: ($0.y - o.y) / s) }, best: [CGFloat] = []
        for _ in 0..<6 {
            var m = [[CGFloat]](repeating: [CGFloat](repeating: 0, count: 6), count: 5) // A x² + B xy + C y² + D x + E y = 1
            for q in pts { let v = [q.x * q.x, q.x * q.y, q.y * q.y, q.x, q.y]; for i in 0..<5 { for j in 0..<5 { m[i][j] += v[i] * v[j] }; m[i][5] += v[i] } }
            for i in 0..<5 { guard let k = (i..<5).max(by: { abs(m[$0][i]) < abs(m[$1][i]) }), abs(m[k][i]) > 1e-9 else { return nil }; m.swapAt(i, k); for r in 0..<5 where r != i { let f = m[r][i] / m[i][i]; for c in i..<6 { m[r][c] -= f * m[i][c] } } }
            best = (0..<5).map { m[$0][5] / m[$0][$0] }
            func off(_ q: CGPoint) -> CGFloat { abs(best[0] * q.x * q.x + best[1] * q.x * q.y + best[2] * q.y * q.y + best[3] * q.x + best[4] * q.y - 1) }
            let e = pts.map(off).sorted(), cut = max(0.012, e[e.count / 2] * 3), keep = pts.filter { off($0) < cut }; if keep.count == pts.count || keep.count < 40 { break }; pts = keep
        }
        let (A, B, C, D, E) = (best[0], best[1], best[2], best[3], best[4]), det = 4 * A * C - B * B; guard det > 1e-9, A > 0 else { return nil }
        let x = (B * E - 2 * C * D) / det, y = (B * D - 2 * A * E) / det, f = 1 + A * x * x + B * x * y + C * y * y, vx = -B / (2 * A); guard f > 0 else { return nil }
        let w = sqrt(f / A), q = A * vx * vx + B * vx + C; guard q > 0 else { return nil }; let t = sqrt(f / q)
        let out = Oval(c: CGPoint(x: o.x + x * s, y: o.y + y * s), w: w * s, low: CGPoint(x: vx * t * s, y: t * s)), fill = CGFloat(p.area)
        return out.low.y / out.w > 0.05 && out.low.y <= out.w * 1.1 && fill > 0 ? out : nil
    }

    /// Where the pink ends before the bottom of the cover, something is in front: the turntable, a plant. The arm's base doesn't count, because the app paints it.
    private static func gap(_ low: [CGPoint], _ q: [CGPoint], _ post: CGRect?) -> [Layout.Stroke] {
        func base(_ x: CGFloat) -> CGFloat { q[3].y + (q[2].y - q[3].y) * (x - q[3].x) / (q[2].x - q[3].x) }
        var pts = low.filter { $0.x > q[3].x - 4 && $0.x < q[2].x + 4 }
        if let r = post { let a = pts.last { $0.x < r.minX - 7 }, b = pts.first { $0.x > r.maxX + 7 }; pts = pts.map { p in p.x < r.minX - 7 || p.x > r.maxX + 7 ? p : CGPoint(x: p.x, y: a.flatMap { a in b.map { a.y + ($0.y - a.y) * (p.x - a.x) / ($0.x - a.x) } } ?? a?.y ?? b?.y ?? p.y) } }
        var out: [Layout.Stroke] = [], run: [CGPoint] = []
        func close() {
            defer { run = [] }; guard let a = run.first, let b = run.last, b.x - a.x > 8, run.contains(where: { base($0.x) - $0.y > 14 }) else { return }
            let thin = run.enumerated().filter { $0.offset % max(1, run.count / 90) == 0 }.map(\.element) + [b], y = max(q[2].y, q[3].y) + 30, line = [CGPoint(x: a.x - 6, y: y), CGPoint(x: a.x - 6, y: a.y)] + thin + [CGPoint(x: b.x + (base(b.x) - b.y > 14 ? 6 : 0), y: b.y), CGPoint(x: b.x, y: y)]
            out += line.enumerated().map { Layout.Stroke(kind: $0.offset == 0 ? "M" : "L", to: CGPoint(x: ($0.element.x * 100).rounded() / 100, y: ($0.element.y * 100).rounded() / 100)) }
        }
        for p in pts { if base(p.x) - p.y > 5 { run.append(p) } else { close() } }; close()
        return out.count > 390 ? [] : out.count == 72 ? out + [out[71]] : out // 72 points is the record's automatic cutout
    }

    init?(_ i: CGImage, _ W: CGFloat) {
        guard let s = Pixels(i, W, most: 1200), let big = Pixels(i, W) else { return nil }
        let all = s.w * s.h, z = s.z
        let cards = Self.spots(s, .card, least: all / 900).compactMap { p in Self.quad(p, z).map { q in (big.hug(q, .card, reach: 10) ?? q, p) } }.sorted { Quad.size($0.0).width > Quad.size($1.0).width }
        guard let first = cards.first else { return nil }
        cover = first.0
        let rest = cards.dropFirst().prefix(8).map(\.0), tall = rest.map { Quad.size($0).height }.max() ?? 1
        shelf = rest.sorted { a, b in let p = Quad.box(a), q = Quad.box(b); return abs(p.midY - q.midY) > tall * 0.5 ? p.midY < q.midY : p.midX < q.midX }
        if let p = Self.spots(s, .record, least: all / 250).max(by: { $0.area < $1.area }), let o = Self.oval(p), CGFloat(p.area) / z / z > .pi * o.w * o.low.y * 0.6 { record = o }
        if let o = record, let p = Self.spots(s, .post, least: all / 20000).filter({ $0.box.width < o.w * 0.6 && abs($0.box.midX - o.c.x) < o.w * 1.9 && $0.box.midY > o.c.y - o.w * 1.5 && $0.box.midY < o.c.y + o.w }).max(by: { $0.area < $1.area }) { post = p.box }
        cut = Self.gap(first.1.bottom, first.0, post)
        clean(big); image = big.image
    }

    /// Removes the marker colors and their reflection around them. Light and dark stay: that's the real light of the place.
    private func clean(_ s: Pixels) {
        let z = s.z, w = s.w
        func each(_ box: CGRect, _ grow: CGFloat, _ f: (Int, CGFloat) -> Void) { // the second number falls from 1 to 0 outside the piece
            let r = box.insetBy(dx: -grow, dy: -grow), x0 = max(0, Int(r.minX * z)), x1 = min(w, Int(r.maxX * z)), y0 = max(0, Int(r.minY * z)), y1 = min(s.h, Int(r.maxY * z)); guard x1 > x0, y1 > y0 else { return }
            for y in y0..<y1 { for x in x0..<x1 { let p = CGPoint(x: CGFloat(x) / z, y: CGFloat(y) / z), dx = max(box.minX - p.x, p.x - box.maxX, 0), dy = max(box.minY - p.y, p.y - box.maxY, 0); f((y * w + x) * 4, min(1, max(0, 1.15 - hypot(dx, dy) / grow))) } }
        }
        func put(_ k: Int, _ v: CGFloat) { s.px[k] = UInt8(min(255, max(0, v))) }
        let cards = shelf + [cover].compactMap { $0 }
        for (i, q) in cards.enumerated() {
            let box = Quad.box(q), grow = box.width * 0.5; var sum: (CGFloat, CGFloat, CGFloat, CGFloat) = (0, 0, 0, 0)
            func near(_ k: Int, _ low: CGFloat) -> Bool { let y = CGFloat(k / 4 / w) / z; return y > box.maxY && y < box.maxY + low }
            let others = cards.enumerated().filter { $0.offset != i }.map(\.element)
            func inside(_ k: Int, _ q: [CGPoint]) -> Bool { // inside the paper, with a few pixels of slack
                let p = CGPoint(x: CGFloat(k / 4 % w) / z, y: CGFloat(k / 4 / w) / z)
                return (0..<4).allSatisfy { let a = q[$0], c = q[($0 + 1) % 4]; return (c.x - a.x) * (p.y - a.y) - (c.y - a.y) * (p.x - a.x) > -5 * hypot(c.x - a.x, c.y - a.y) }
            }
            each(box, grow) { k, a in // the color of the table around it, where the pink didn't reach
                guard a < 1, near(k, grow) else { return }; let r = CGFloat(s.px[k]), g = CGFloat(s.px[k + 1]), b = CGFloat(s.px[k + 2]); if min(r, b) < g, g > 12, g < r { sum = (sum.0 + r, sum.1 + g, sum.2 + b, sum.3 + 1) }
            }
            let table: (CGFloat, CGFloat)? = sum.3 > 200 ? (min(3, sum.0 / sum.1), min(1.2, sum.2 / sum.1)) : nil
            each(box, grow) { k, a in
                if a < 1.15, !inside(k, q), others.contains(where: { inside(k, $0) }) { return }
                let r = CGFloat(s.px[k]), g = CGFloat(s.px[k + 1]), b = CGFloat(s.px[k + 2]), e = min(r, b) - g, m = max(r, b), x = CGFloat(k / 4 % w) / z
                if let table, near(k, grow), !inside(k, q), x > box.minX - box.width * 0.06, x < box.maxX + box.width * 0.06 { // the reflection on the table: green didn't change, and the table tells the rest
                    let f = min(1, max(0, b - g * table.1) / max(1, m) / 0.1) * min(1, a * 1.6); put(k, r + (min(r, g * table.0) - r) * f); put(k + 2, b + (g * table.1 - b) * f); return
                }
                guard e > 0 else { return }
                if let table, i == cards.count - 1, !cut.isEmpty, e < m * 0.36, CGFloat(k / 4 / w) / z > box.midY { let f = min(1, e / m / 0.08); put(k, r + (min(r, g * table.0) - r) * f); put(k + 2, b + (g * table.1 - b) * f); return } // whatever is in front of the cover picked up the pink too
                if e > m * 0.12, inside(k, q) { // the marker: paper, with half the tone of the light
                    let f = min(1, e / m / 0.6); put(k, r + (m * 0.93 - r) * f * 0.55); put(k + 2, b + (m * 0.93 - b) * f * 0.55); put(k + 1, g + (min(r, b) - g + (m * 0.93 - min(r, b)) * 0.6 * f))
                } else { put(k, r - e * a * 0.5); put(k + 2, b - e * a); }
            }
        }
        if let o = record { let b = CGRect(x: o.c.x - o.w, y: o.c.y - o.low.y, width: 2 * o.w, height: 2 * o.low.y); each(b, o.w * 0.3) { k, a in
            let r = CGFloat(s.px[k]), g = CGFloat(s.px[k + 1]), b = CGFloat(s.px[k + 2]); if s.keyed(k, .record) || g - max(r, b) > 12 { put(k + 1, g + (max(r, b) - g) * a) }
        } }
        if let r = post { // the base leaves the photo, and the app paints its own in the same place: each row is stitched from what lies on both sides
            let x0 = max(4, Int((r.minX - 5) * z)), x1 = min(w - 5, Int((r.maxX + 5) * z)), y0 = max(0, Int((r.minY - 5) * z)), y1 = min(s.h, Int((r.maxY + 5) * z)); guard x1 > x0 else { return }
            let n = x1 - x0
            for y in y0..<y1 { for i in 0..<n { let t = CGFloat(i) / CGFloat(n), a = (y * w + max(0, x0 - 1 - i % max(4, n / 2))) * 4, b = (y * w + min(w - 1, x1 + 1 + (n - i) % max(4, n / 2))) * 4, k = (y * w + x0 + i) * 4; for c in 0..<3 { put(k + c, CGFloat(s.px[a + c]) * (1 - t) + CGFloat(s.px[b + c]) * t) } } }
        }
    }
}

extension Layout {
    /// Fits everything to a new photo: by the colors, if it has them; otherwise by the white paper and the vinyl. With colors, returns the cleaned photo.
    mutating func read(_ i: CGImage) -> Keyed? {
        if let p = glow(i) { light = p }; guard let c = Keyed(i, W) else { sense(i); return nil }
        let was = self; if c.record == nil, let j = c.image { sense(j) }; fit(c); if sane { return c }; self = was; sense(i); return nil
    }
    /// The brightest point near where the light usually is.
    private func glow(_ i: CGImage) -> CGPoint? {
        guard let l = light, let s = Pixels(i, W, most: 96) else { return nil }; let far = W * (tall ? 0.24 : 0.16); var best: (CGFloat, CGPoint)?, n: CGFloat = 0, mean: CGFloat = 0
        for y in 1..<s.h - 1 { for x in 1..<s.w - 1 {
            let p = CGPoint(x: (CGFloat(x) + 0.5) / s.z, y: (CGFloat(y) + 0.5) / s.z), d = hypot(p.x - l.x, p.y - l.y); guard d < far else { continue }
            var v: CGFloat = 0; for a in -1...1 { for b in -1...1 { v += s.value(((y + a) * s.w + x + b) * 4, .light) / 9 } }; mean += v; n += 1; v -= d / far * 0.08; if v > (best?.0 ?? 0) { best = (v, p) }
        } }
        return best.flatMap { $0.0 > 0.5 && $0.0 > mean / n * 1.5 ? $0.1 : nil }
    }
    /// Puts each piece where its color was. The theme gets as many covers as the photo has.
    mutating func fit(_ c: Keyed) {
        if let q = c.cover { sleeve = q; blank = true }; shelf = c.shelf; shelfBlank = true; cut = c.cut
        if let o = c.record { turn(Disc(o, in: size, painted: true)); disc.pin = nil; post = false }
        if let p = c.post { post = true; let q = disc.plane(CGPoint(x: p.midX, y: p.maxY - disc.b * 0.09), at: -0.05); arm = disc.pull(disc.at(q.x, q.y, Arm.h)) }
        // the lyrics go in the gap between the shelf, the cover and the record
        let s = Quad.box(sleeve), up = shelf.isEmpty ? H * 0.12 : shelf.map { Quad.box($0).maxY }.max()! + 100, x = shelf.map { Quad.box($0).minX }.min() ?? W * 0.08
        let r = tall ? CGRect(x: shelf.isEmpty ? W * 0.12 : x, y: up, width: (shelf.map { Quad.box($0).maxX }.max() ?? W * 0.88) - (shelf.isEmpty ? W * 0.12 : x), height: s.minY - 40 - up) : CGRect(x: x, y: up, width: s.minX - 60 - x, height: disc.oval.top.y - 50 - up); if r.width >= 300, r.height >= 140 { lyrics = CGRect(x: r.minX, y: r.minY, width: min(r.width, 1000), height: min(r.height, 420)) }
        crop()
    }
}
