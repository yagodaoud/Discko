import AppKit
import CoreImage

// MARK: - From the dragged outline to the camera's numbers

/// The record's outline as the person sees it: the middle, the half width and the lowest point (from the middle).
struct Oval: Equatable {
    var c: CGPoint, w: CGFloat, low: CGPoint
    var left: CGPoint { CGPoint(x: c.x - w, y: c.y) }
    var right: CGPoint { CGPoint(x: c.x + w, y: c.y) }
    var top: CGPoint { CGPoint(x: c.x - low.x, y: c.y - low.y) }
    var bottom: CGPoint { CGPoint(x: c.x + low.x, y: c.y + low.y) }
}

extension Disc {
    /// A circle lying flat, seen by a camera with no sideways tilt, falls on x = cx + (aX + dZ)/(1 - kZ), y = cy + bZ/(1 - kZ).
    /// The top and bottom points are Z = ∓1; the widest is at Z = k. That turns the ellipse and the camera into each other with no approximation.
    var oval: Oval {
        let q = 1 - k * k
        return Oval(c: CGPoint(x: cx + d * k / q, y: cy + b * k / q), w: a / sqrt(q), low: CGPoint(x: d / q, y: b / q))
    }
    /// `k` is how much the far side shrinks. Without it, that of an ordinary lens is used. `size` is the size of the photo.
    init(_ o: Oval, k want: CGFloat? = nil, in size: CGSize, painted: Bool = false) {
        let far = 1.05 * max(size.width, size.height)
        func solve(_ k: CGFloat) -> (cy: CGFloat, a: CGFloat, b: CGFloat, sin: CGFloat) {
            let q = 1 - k * k, a = o.w * sqrt(q), b = o.low.y * q, cy = o.c.y - o.low.y * k
            return (cy, a, b, min(0.9995, max(0.03, (b - (cy - size.height / 2) * k) / a)))
        }
        var k = want ?? 0
        if want == nil { for _ in 0..<30 { let s = solve(k); k = min(0.35, s.a / far * sqrt(1 - s.sin * s.sin)) } }
        let s = solve(k), cos = sqrt(1 - s.sin * s.sin), tilt = want == nil ? s.a / far * s.sin : min(0.3, k / max(0.2, cos) * s.sin)
        self.init(cx: o.c.x - o.low.x * k, cy: s.cy, a: s.a, b: s.b, d: o.low.x * (1 - k * k), k: k, e: max(0, s.a * cos - (s.cy - size.height / 2) * tilt), k2: tilt, painted: painted)
        e = min(e, a * 1.6)
    }
    /// The center pin only slides along the line between the back and the front points: it is what tells the perspective.
    static func depth(_ o: Oval, pinAt y: CGFloat) -> CGFloat { o.low.y < 1 ? 0 : min(0.35, max(0, (o.c.y - y) / o.low.y)) }

    func at(_ X: CGFloat, _ Z: CGFloat, _ h: CGFloat = 0) -> CGPoint { let w = 1 - k * Z - k2 * h; return CGPoint(x: cx + (a * X + d * Z) / w, y: cy + (b * Z - e * h) / w) }
    /// Where the arm's base sits, in record radii.
    func plane(_ p: CGPoint, at h: CGFloat = Arm.h) -> CGPoint { let w0 = 1 - k2 * h, Z = ((p.y - cy) * w0 + e * h) / (b + (p.y - cy) * k); return CGPoint(x: ((p.x - cx) * (w0 - k * Z) - d * Z) / a, y: Z) }
    static let reach: ClosedRange<CGFloat> = 1.08...1.6
    func reaches(_ p: CGPoint) -> Bool { let q = plane(p); return Self.reach.contains(hypot(q.x, q.y)) }
    /// The possible place closest to the one asked for.
    func pull(_ p: CGPoint) -> CGPoint {
        let q = plane(p), r = hypot(q.x, q.y); guard r.isFinite, r > 0.01, !Self.reach.contains(r) else { return r.isFinite && r > 0.01 ? p : at(1.12, -0.62, Arm.h) }
        let s = min(1.59, max(1.09, r)) / r; return at(q.x * s, q.y * s, Arm.h)
    }
}

/// Four corners: top left, top right, bottom right, bottom left.
enum Quad {
    static func fits(_ q: [CGPoint]) -> Bool {
        guard q.count == 4 else { return false }
        return (0..<4).allSatisfy { i in let a = q[i], b = q[(i + 1) % 4], c = q[(i + 2) % 4]; return hypot(b.x - a.x, b.y - a.y) >= 24 && (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x) > 200 } && q[1].x > q[0].x
    }
    /// The outer outline of a bunch of points.
    static func hull(_ pts: [CGPoint]) -> [CGPoint] {
        func half(_ l: [CGPoint]) -> [CGPoint] { var h: [CGPoint] = []; for p in l { while h.count > 1, case let a = h[h.count - 2], case let b = h[h.count - 1], (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) <= 0 { h.removeLast() }; h.append(p) }; return h.dropLast() }
        let l = pts.sorted { ($0.x, $0.y) < ($1.x, $1.y) }; return half(l) + half(l.reversed())
    }
    static func box(_ q: [CGPoint]) -> CGRect { let x = q.map(\.x), y = q.map(\.y); return CGRect(x: x.min()!, y: y.min()!, width: x.max()! - x.min()!, height: y.max()! - y.min()!) }
    static func of(_ r: CGRect) -> [CGPoint] { [CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.minY), CGPoint(x: r.maxX, y: r.maxY), CGPoint(x: r.minX, y: r.maxY)] }
    /// Crooked enough for the cover to need perspective.
    static func skewed(_ q: [CGPoint]) -> Bool { let b = box(q), r = of(b), most = max(b.width, b.height) * 0.025; return zip(q, r).contains { hypot($0.x - $1.x, $0.y - $1.y) > most } }
    static func size(_ q: [CGPoint]) -> CGSize {
        func far(_ i: Int, _ j: Int) -> CGFloat { hypot(q[i].x - q[j].x, q[i].y - q[j].y) }
        return CGSize(width: max(far(0, 1), far(3, 2)), height: max(far(0, 3), far(1, 2)))
    }
    /// From the unit square to the four corners, with perspective.
    static func warp(_ q: [CGPoint]) -> (CGPoint) -> CGPoint {
        let s = CGPoint(x: q[0].x - q[1].x + q[2].x - q[3].x, y: q[0].y - q[1].y + q[2].y - q[3].y), u = CGPoint(x: q[1].x - q[2].x, y: q[1].y - q[2].y), v = CGPoint(x: q[3].x - q[2].x, y: q[3].y - q[2].y)
        let t = u.x * v.y - v.x * u.y, g = (s.x * v.y - v.x * s.y) / t, h = (u.x * s.y - s.x * u.y) / t
        return { p in
            let w = g * p.x + h * p.y + 1
            return CGPoint(x: ((q[1].x - q[0].x + g * q[1].x) * p.x + (q[3].x - q[0].x + h * q[3].x) * p.y + q[0].x) / w, y: ((q[1].y - q[0].y + g * q[1].y) * p.x + (q[3].y - q[0].y + h * q[3].y) * p.y + q[0].y) / w)
        }
    }
}

// MARK: - The theme as a camera

extension Camera {
    /// What only an outside theme says.
    struct Own {
        var file: URL?, image: CGImage?, mask: URL?, lamp: NSColor?, ink: NSColor?
        var wall = CGRect.zero, cut: CGPath?, front: [[CGPoint]] = []
        var paper = true, shelfPaper = true, vinyl = false, arm = true, post = false, light = true, steel = false, float = false
    }
}

extension Layout {
    var size: CGSize { CGSize(width: W, height: H) }
    /// The camera of one of the app's own scenes, in the theme format.
    init(_ c: Camera, image: String) {
        self.image = image; H = c.H; tall = c.tall; disc = Disc(cx: c.cx, cy: c.cy, a: c.a, b: c.b, d: c.d, k: c.k, e: c.e, k2: c.k2)
        disc.pin = CGRect(x: c.pin.l, y: c.pin.t, width: c.pin.r - c.pin.l, height: c.pin.b - c.pin.t); arm = c.hole; light = c.lamp; sleeve = c.sleeve; shelf = c.shelf; lyrics = c.wall
        c.front?.applyWithBlock { e in let p = e.pointee.points
            switch e.pointee.type { case .moveToPoint: cut.append(Stroke(kind: "M", to: p[0])); case .addLineToPoint: cut.append(Stroke(kind: "L", to: p[0])); case .addQuadCurveToPoint: cut.append(Stroke(kind: "Q", to: p[1], by: p[0])); default: break }
        }
    }
    var path: CGPath? {
        guard !cut.isEmpty else { return nil }
        let p = CGMutablePath(); for s in cut { switch s.kind { case "M": if !p.isEmpty { p.closeSubpath() }; p.move(to: s.to); case "L": p.addLine(to: s.to); default: p.addQuadCurve(to: s.to, control: s.by) } }
        p.closeSubpath(); return p
    }
    /// The record passes in front of the cover when the two cross in the photo.
    mutating func crop() {
        let n = 72; guard cut.isEmpty || cut.count == n else { return } // a hand-made cutout knows better: run it through the box too
        let o = disc.oval, ring = (0..<n).map { i -> CGPoint in let t = CGFloat(i) / CGFloat(n) * 2 * .pi; return CGPoint(x: o.c.x + o.w * cos(t) + o.low.x * sin(t), y: o.c.y + o.low.y * sin(t)) }
        let p = CGMutablePath(), q = CGMutablePath(); p.addLines(between: ring); p.closeSubpath(); q.addLines(between: sleeve); q.closeSubpath()
        func r(_ v: CGFloat) -> CGFloat { (v * 100).rounded() / 100 }
        cut = p.intersects(q) ? ring.enumerated().map { Stroke(kind: $0.offset == 0 ? "M" : "L", to: CGPoint(x: r($0.element.x), y: r($0.element.y))) } : []
    }
    func camera(_ name: String, _ home: URL?, _ lamp: Int?, ink: Int? = nil, image pic: CGImage? = nil) -> Camera {
        let d = disc, w = d.a * 0.026, pin = d.pin ?? CGRect(x: d.cx - w, y: d.cy - max(d.e * 0.08, w * 1.4), width: 2 * w, height: max(d.e * 0.08, w * 1.4) + 1)
        var c = Camera(name: name, W: W, H: H, cx: d.cx, cy: d.cy, a: d.a, b: d.b, d: d.d, k: d.k, e: d.e, k2: d.k2, hole: arm ?? d.at(1.12, -0.62, Arm.h), lamp: light ?? CGPoint(x: W * 0.15, y: H * 0.5),
                       pin: (pin.minX, pin.minY, pin.maxX, pin.maxY), arm: .zero, sleeve: sleeve, shelf: shelf, tall: tall)
        c.own = Camera.Own(file: home?.appendingPathComponent(image), image: pic, mask: mask.flatMap { m in home?.appendingPathComponent(m) }, lamp: lamp.flatMap { NSColor(cgColor: hex($0)) }, ink: ink.flatMap { NSColor(cgColor: hex($0)) }, wall: lyrics ?? .zero, cut: path, front: front,
                           paper: blank, shelfPaper: shelfBlank, vinyl: d.painted, arm: arm != nil, post: post, light: light != nil, steel: d.pin == nil, float: float)
        return c
    }
}

extension Pack {
    /// One of the app's scenes as a theme: serves as a starting point and as proof that the format is up to it.
    init(scene t: Theme, id: String) {
        self.id = id; name = tr(t.title); author = "Discko"; license = "MIT"; source = "ai"; swatch = t.swatch
        mood = ["morning": "day", "rain": "rain"][t.photo] ?? "night"; weather = ["morning": "leaves", "rain": "rain"][t.photo] ?? "none"
        wide = Layout(.wide, image: "wide.webp"); tall = Layout(.tall, image: "tall.webp")
        if let p = t.palette { func n(_ c: NSColor) -> Int { let c = c.usingColorSpace(.sRGB)!; return Int((c.redComponent * 255).rounded()) << 16 | Int((c.greenComponent * 255).rounded()) << 8 | Int((c.blueComponent * 255).rounded()) }; room = (n(p.room), n(p.light), p.strength) }
    }
    /// That scene's photos, which live inside the app.
    static func stock(_ t: Theme) -> (String) throws -> Data { { n in
        guard let u = Bundle.main.url(forResource: "\(n.hasPrefix("tall") ? "tall" : "wide")-\(t.photo)", withExtension: "webp", subdirectory: "img") else { throw Flaw("Falta a imagem “%@”.", n) }; return try Data(contentsOf: u)
    } }
    /// The right photo for the window's shape. If the theme only has one, it serves both.
    func camera(tall t: Bool) -> Camera? { (t ? tall ?? wide : wide ?? tall).map { $0.camera("\(id)/\($0.tall ? "tall" : "wide")/\(mark)", home, light, ink: ink, image: pics[$0.image]) } }
}

// MARK: - Pieces painted when the photo doesn't have its own

private let warper = CIContext(options: [.cacheIntermediates: false, .workingColorSpace: NSNull()])

extension Painter {
    /// Cover with no white paper under it, or tilted: painted flat and then put in perspective.
    func poster(_ art: CGImage?, _ q: [CGPoint], card: Card?, paper: Bool) -> (IOSurface, CGRect)? {
        let z = Quad.size(q), w = max(1, z.width.rounded()), h = max(1, z.height.rounded()), whole = CGRect(x: 0, y: 0, width: w, height: h)
        guard w < 9000, h < 9000, let flat = bitmap(Int(w), Int(h), { c in
            if let art { c.put(art, whole) } else { fallback(c, whole) }
            if !paper { c.setFillColor(shade); c.fill(whole) }
            if let card { print(card, c, whole) }
        }) else { return nil }
        let m = paper ? 0 : 40 * px, box = Quad.box(q).insetBy(dx: -m, dy: -m).integral
        // in Core Image the origin is at the bottom
        func up(_ p: CGPoint) -> CIVector { CIVector(x: p.x - box.minX, y: box.maxY - p.y) }
        let bent = CIImage(cgImage: flat, options: [.colorSpace: NSNull()]).applyingFilter("CIPerspectiveTransform", parameters: ["inputTopLeft": up(q[0]), "inputTopRight": up(q[1]), "inputBottomRight": up(q[2]), "inputBottomLeft": up(q[3])])
        guard let pic = warper.createCGImage(bent, from: CGRect(origin: .zero, size: box.size), format: .BGRA8, colorSpace: sRGB) else { return nil }
        let img = sheet(Int(box.width), Int(box.height)) { c in
            c.translateBy(x: -box.minX, y: -box.minY)
            if !paper { // the shadow holds the cover to the wall or the table
                let loose = card == nil && cam.own?.float == true // floating in the air, there is no wall to take the shadow
                c.saveGState(); if !loose { c.setShadow(offset: CGSize(width: 5 * px, height: -9 * px), blur: 26 * px, color: rgba(0, 0, 0, 0.62)) }; c.path(q); c.setFillColor(rgba(20, 16, 14)); c.fillPath(); c.restoreGState()
            }
            c.saveGState(); c.path(q); c.clip(); c.put(pic, box)
            if paper, let light = plate.region(box) { c.setBlendMode(.multiply); c.put(light, box); c.setBlendMode(.normal) }
            c.path(q); c.setStrokeColor(rgba(60, 50, 40, 0.18)); c.setLineWidth(4 * px); c.strokePath(); c.restoreGState()
            if card != nil, let front = cam.front { var t = CGAffineTransform(a: px, b: 0, c: 0, d: px, tx: origin.x * scale, ty: origin.y * scale); c.setBlendMode(.clear); c.addPath(front.copy(using: &t)!); c.fillPath() }
        }
        return img.map { ($0, box) }
    }
    /// How much the time of day darkens a cover painted by the app.
    private var shade: CGColor { ["night": rgba(34, 17, 6, 0.3), "rain": rgba(8, 16, 24, 0.28)][scene] ?? rgba(20, 14, 8, 0.08) }

    /// The whole vinyl and the arm's base, for a photo with no turntable.
    func platter() -> (IOSurface, CGRect)? {
        guard let own = cam.own, own.vinyl || own.post else { return nil }
        func ring(_ r: CGFloat, _ h: CGFloat, at c: CGPoint = .zero) -> [CGPoint] { (0..<180).map { let t = CGFloat($0) / 90 * .pi; return cam.at(c.x + r * cos(t), c.y + r * sin(t), h) } }
        let foot = Arm(cam).p, all = ring(1.12, -0.1) + ring(1.12, 0.05) + (own.post ? ring(0.2, -0.05, at: foot) + ring(0.2, 0.12, at: foot) : [])
        let box = toPx(Quad.box(all).insetBy(dx: -40, dy: -40)).integral
        let img = sheet(Int(box.width), Int(box.height)) { c in
            c.translateBy(x: -box.minX + origin.x * scale, y: -box.minY + origin.y * scale); c.scaleBy(x: px, y: px)
            func fill(_ p: [CGPoint], _ color: CGColor) { c.setFillColor(color); c.path(p); c.fillPath() }
            /// A cylinder: the side goes from the bottom outline to the top one.
            func drum(_ r: CGFloat, _ low: CGFloat, _ high: CGFloat, at p: CGPoint = .zero, _ side: [(CGFloat, CGColor)], _ top: CGColor) {
                let a = ring(r, low, at: p), b = ring(r, high, at: p), box = Quad.box(a + b)
                c.saveGState(); c.path(Quad.hull(a + b)); c.clip()
                c.drawLinearGradient(gradient(side), start: CGPoint(x: box.minX, y: 0), end: CGPoint(x: box.maxX, y: 0), options: []); c.restoreGState(); fill(b, top)
            }
            func ground(_ p: [CGPoint], _ blur: CGFloat) { c.saveGState(); c.setShadow(offset: CGSize(width: 8 * px, height: -10 * px), blur: blur * px, color: rgba(0, 0, 0, 0.7)); fill(p, rgba(0, 0, 0)); c.restoreGState() }
            if own.vinyl {
                ground(ring(1, -0.06), 34)
                drum(1.0, -0.07, -0.005, [(0, hex(0x4d3a1b)), (0.25, hex(0xc49a4c)), (0.4, hex(0xffe6ae)), (0.6, hex(0xb0863c)), (1, hex(0x3a2a12))], hex(0x2a2018))
                fill(ring(0.99, 0), hex(0x0e0c0b))
                for i in 0..<34 { let r = 0.4 + CGFloat(i) * 0.0171; c.path(ring(r, 0)); c.setStrokeColor(rgba(255, 246, 232, i % 9 == 4 ? 0.11 : 0.045)); c.setLineWidth(max(0.6, cam.a * 0.0035)); c.strokePath() }
                // two beams of light, as on every vinyl
                c.saveGState(); c.path(ring(0.985, 0)); c.clip()
                for (t, a) in [(-2.3, 0.2), (0.84, 0.16)] as [(CGFloat, CGFloat)] { for j in 0..<7 {
                    let w = 0.05 + CGFloat(j) * 0.035; var p = [cam.at(0, 0)]; for s in stride(from: -w, through: w, by: w / 6) { p.append(cam.at(1.05 * cos(t + s), 1.05 * sin(t + s))) }; fill(p, rgba(255, 238, 214, a / 7))
                } }
                c.restoreGState()
                fill(ring(0.36, 0), hex(0x15100d)); fill(ring(0.345, 0), hex(0xd9cfbf))
            }
            if own.post {
                ground(ring(0.12, -0.04, at: foot), 16)
                let steel: [(CGFloat, CGColor)] = [(0, hex(0x2f2b28)), (0.12, hex(0x8f8780)), (0.24, hex(0xe9e2d8)), (0.33, hex(0xa49c93)), (0.5, hex(0x5f5953)), (0.62, hex(0x8b847c)), (0.8, hex(0xcfc7bc)), (0.9, hex(0x77706a)), (1, hex(0x2a2623))]
                drum(0.115, -0.055, -0.03, at: foot, steel, hex(0x86807a)); drum(0.074, -0.03, 0.125, at: foot, steel, hex(0x9a938b))
                let cap = ring(0.066, 0.125, at: foot), box = Quad.box(cap); c.saveGState(); c.path(cap); c.clip(); c.drawLinearGradient(gradient([(0, hex(0x7d766f)), (0.35, hex(0xd9d2c8)), (0.6, hex(0x8d867e)), (1, hex(0xb8b0a6))]), start: CGPoint(x: box.minX, y: box.minY), end: CGPoint(x: box.maxX, y: box.maxY), options: []); c.restoreGState()
                c.path(cap); c.setStrokeColor(hex(0xf3ebdf, 0.5)); c.setLineWidth(cam.a * 0.004); c.strokePath()
            }
            c.setBlendMode(.sourceAtop); c.setFillColor(shade); c.fill(CGRect(x: -1e4, y: -1e4, width: 3e4, height: 3e4))
        }
        return img.map { ($0, box) }
    }

    /// The piece of the photo itself that passes in front of everything. Already in the theme's color.
    func foreground() -> IOSurface? {
        guard let own = cam.own, !own.front.isEmpty || own.mask != nil else { return nil }
        let whole = CGRect(x: 0, y: 0, width: plate.w, height: plate.h)
        return sheet(plate.w, plate.h) { c in
            guard let pic = plate.region(whole) else { return }
            if !own.front.isEmpty {
                c.saveGState(); for p in own.front { c.addLines(between: p.map(toPx)); c.closePath() }; c.clip(using: .winding); c.put(pic, whole); c.restoreGState()
            }
            if let u = own.mask, let m = Picture.open(u), let cutout = bitmap(plate.w, plate.h, { b in b.put(m, toPx(CGRect(x: 0, y: 0, width: cam.W, height: cam.H))); b.setBlendMode(.sourceIn); b.put(pic, whole) }) { c.put(cutout, whole) }
        }
    }
}
