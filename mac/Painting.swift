import AppKit
import ImageIO
import IOSurface

// MARK: - Camera measured on the photo (everything in pixels of the original image)

/// A point (X,Z) of the record (radius 1) at height h falls on
///   x = cx + (aX + dZ)/w ;  y = cy + (bZ - e h)/w ;  w = 1 - kZ - k2 h
struct Camera {
    let name: String
    let W, H, cx, cy, a, b, d, k, e, k2: CGFloat
    let hole, lamp: CGPoint
    let pin: (l: CGFloat, t: CGFloat, r: CGFloat, b: CGFloat)
    let arm: CGRect
    let sleeve: [CGPoint]
    let shelf: [[CGPoint]]
    let tall: Bool
    /// Only in outside themes.
    var own: Own?
    /// Free stretch of wall, where the lyrics go.
    var wall: CGRect { own != nil ? own!.wall : tall ? CGRect(x: 197, y: 955, width: 1140, height: 235) : CGRect(x: 690, y: 548, width: 760, height: 400) }

    func at(_ X: CGFloat, _ Z: CGFloat, _ h: CGFloat = 0) -> CGPoint {
        let w = 1 - k * Z - k2 * h
        return CGPoint(x: cx + (a * X + d * Z) / w, y: cy + (b * Z - e * h) / w)
    }

    /// Foreground that passes in front of the cover in the portrait photo: record, tabletop and arm post.
    var front: CGPath? {
        guard own == nil else { return own!.cut }
        guard tall else { return nil }
        let p = CGMutablePath()
        func l(_ x: CGFloat, _ y: CGFloat) { p.addLine(to: CGPoint(x: x, y: y)) }
        func q(_ cx: CGFloat, _ cy: CGFloat, _ x: CGFloat, _ y: CGFloat) { p.addQuadCurve(to: CGPoint(x: x, y: y), control: CGPoint(x: cx, y: cy)) }
        p.move(to: CGPoint(x: 600, y: 1990))
        for i in 0...40 { let t = -0.25 + CGFloat(i) / 40 * 1.15; p.addLine(to: at(sin(t), -cos(t))) }
        l(1000, 1838); l(1074, 1838); l(1074, 1788); q(1075, 1773, 1112, 1773); q(1150, 1773, 1151, 1788)
        l(1151, 1838); l(1172, 1838); q(1216, 1839, 1230, 1862); l(1266, 1990)
        p.closeSubpath()
        return p
    }

    private static func quad(_ v: [CGFloat]) -> [CGPoint] { stride(from: 0, to: 8, by: 2).map { CGPoint(x: v[$0], y: v[$0 + 1]) } }

    static let wide = Camera(name: "wide", W: 2720, H: 1530, cx: 970, cy: 1134, a: 299.3, b: 90, d: -38.5, k: 0.099, e: 285, k2: 0.031,
        hole: .init(x: 1327, y: 1070), lamp: .init(x: 410, y: 900), pin: (962.2, 1112, 977.9, 1134.7), arm: .init(x: 560, y: 930, width: 1040, height: 480),
        sleeve: quad([1502, 617, 2099.5, 616.5, 2106.5, 1219, 1504, 1220]),
        shelf: [quad([692.7, 145, 994.4, 144.5, 993.2, 427, 689.3, 427]), quad([1037.6, 145, 1339, 145, 1339, 427, 1035.8, 427]),
                quad([1381.6, 144.5, 1683.5, 144.5, 1685.6, 427, 1383.6, 427]), quad([1728.1, 144.5, 2029.8, 144.5, 2034, 427, 1730.8, 427])], tall: false)
    static let tall = Camera(name: "tall", W: 1530, H: 2720, cx: 697, cy: 1917, a: 364.3, b: 127.4, d: -26, k: 0.136, e: 341, k2: 0.051,
        hole: .init(x: 1117, y: 1832.5), lamp: .init(x: 190, y: 1560), pin: (688.2, 1890.5, 706.5, 1918.5), arm: .init(x: 200, y: 1700, width: 1200, height: 560),
        sleeve: quad([753, 1216, 1441.5, 1215.5, 1445.5, 1911, 754, 1911]),
        shelf: [quad([195.4, 564.5, 545.6, 563.5, 545, 893, 193.3, 893]), quad([593, 564.5, 940.4, 563.5, 942.4, 893, 593, 893]),
                quad([989.7, 563.5, 1338.4, 563.5, 1340.8, 893, 991.7, 893])], tall: true)
}

// MARK: - Drawing tools (always with the origin at the top left)

let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!
private let bgra = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue

func rgba(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> CGColor { CGColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: a) }
func hex(_ v: Int, _ a: CGFloat = 1) -> CGColor { rgba(CGFloat(v >> 16 & 255), CGFloat(v >> 8 & 255), CGFloat(v & 255), a) }
func gradient(_ stops: [(CGFloat, CGColor)]) -> CGGradient { CGGradient(colorsSpace: sRGB, colors: stops.map(\.1) as CFArray, locations: stops.map(\.0))! }

func bitmap(_ w: Int, _ h: Int, _ draw: (CGContext) -> Void) -> CGImage? {
    guard w > 0, h > 0, let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: sRGB, bitmapInfo: bgra) else { return nil }
    c.translateBy(x: 0, y: CGFloat(h)); c.scaleBy(x: 1, y: -1); c.interpolationQuality = .high
    draw(c)
    return c.makeImage()
}

/// Drawing sheet in an IOSurface: app and GPU use the same memory, and the GPU converts the color.
func surface(_ w: Int, _ h: Int) -> IOSurface? {
    guard w > 0, h > 0, let s = IOSurface(properties: [.width: w, .height: h, .bytesPerElement: 4, .pixelFormat: 0x42475241 as UInt32]) else { return nil }
    IOSurfaceSetValue(unsafeBitCast(s, to: IOSurfaceRef.self), "IOSurfaceColorSpace" as CFString, CGColorSpace.sRGB)
    return s
}
func sheet(_ w: Int, _ h: Int, _ draw: (CGContext) -> Void) -> IOSurface? {
    guard let s = surface(w, h) else { return nil }
    s.lock(options: [], seed: nil); defer { s.unlock(options: [], seed: nil) }
    guard let c = CGContext(data: s.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: s.bytesPerRow, space: sRGB, bitmapInfo: bgra) else { return nil }
    c.clear(CGRect(x: 0, y: 0, width: w, height: h))
    c.translateBy(x: 0, y: CGFloat(h)); c.scaleBy(x: 1, y: -1); c.interpolationQuality = .high
    draw(c)
    return s
}

/// Rounded dark tag with a short text.
func chip(_ text: String, _ pt: CGFloat, _ height: CGFloat, _ scale: CGFloat) -> (IOSurface?, CGSize) {
    let f = NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: pt, weight: .semibold), .foregroundColor: NSColor.white]), z = f.size()
    let size = CGSize(width: ceil(z.width) + height * 0.9, height: height)
    return (sheet(Int(size.width * scale), Int(size.height * scale)) { c in
        c.scaleBy(x: scale, y: scale)
        let r = CGRect(origin: .zero, size: size).insetBy(dx: 0.5, dy: 0.5), shape = CGPath(roundedRect: r, cornerWidth: r.height / 2, cornerHeight: r.height / 2, transform: nil)
        c.addPath(shape); c.setFillColor(rgba(24, 19, 17, 0.86)); c.fillPath(); c.addPath(shape); c.setStrokeColor(rgba(255, 255, 255, 0.28)); c.setLineWidth(1); c.strokePath()
        let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true)
        f.draw(at: CGPoint(x: (size.width - z.width) / 2, y: (size.height - z.height) / 2)); NSGraphicsContext.current = old
    }, size)
}

extension CGContext {
    /// Image right side up, with the origin at the top.
    func put(_ i: CGImage, _ r: CGRect) {
        saveGState(); translateBy(x: r.minX, y: r.maxY); scaleBy(x: 1, y: -1); draw(i, in: CGRect(origin: .zero, size: r.size)); restoreGState()
    }
    func path(_ pts: [CGPoint]) { beginPath(); addLines(between: pts); closePath() }
    /// Elliptical radial blob.
    func blob(_ c: CGPoint, _ rx: CGFloat, _ ry: CGFloat, _ g: CGGradient) {
        saveGState(); translateBy(x: c.x, y: c.y); scaleBy(x: rx, y: ry)
        drawRadialGradient(g, startCenter: .zero, startRadius: 0, endCenter: .zero, endRadius: 1, options: []); restoreGState()
    }
}

func decode(_ source: CGImageSource, max: Int) -> CGImage? {
    CGImageSourceCreateThumbnailAtIndex(source, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: max,
                                                    kCGImageSourceShouldCacheImmediately: true, kCGImageSourceCreateThumbnailWithTransform: true] as CFDictionary)
}
func photo(_ name: String) -> CGImageSource? {
    Bundle.main.url(forResource: name, withExtension: "webp", subdirectory: "img").flatMap { CGImageSourceCreateWithURL($0 as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) }
}

// MARK: - Scene photo at the exact size of the screen

/// Lives in an IOSurface: the same memory serves the app and the GPU, with no second copy.
final class Plate {
    let surface: IOSurface, w: Int, h: Int

    init?(_ cam: Camera, _ name: String, _ wash: Palette?, _ decor: Decor, w: Int, h: Int, crop: CGRect) {
        guard let s = Discko.surface(w, h) else { return nil }
        surface = s; self.w = w; self.h = h
        let ok: Bool = autoreleasepool {
            guard let img = cam.own.map({ $0.image ?? $0.file.flatMap(Picture.open) }) ?? photo("\(cam.name)-\(name)").flatMap({ CGImageSourceCreateImageAtIndex($0, 0, [kCGImageSourceShouldCache: false] as CFDictionary) }) else { return false }
            s.lock(options: [], seed: nil); defer { s.unlock(options: [], seed: nil) }
            guard let c = CGContext(data: s.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: s.bytesPerRow, space: sRGB, bitmapInfo: bgra) else { return false }
            c.interpolationQuality = .high
            c.draw(img, in: CGRect(x: crop.minX, y: CGFloat(h) - crop.maxY, width: crop.width, height: crop.height))
            if let wash {
                c.translateBy(x: 0, y: CGFloat(h)); c.scaleBy(x: 1, y: -1)
                let z = crop.width / cam.W, papers = CGMutablePath()
                func at(_ p: CGPoint) -> CGPoint { CGPoint(x: crop.minX + p.x * z, y: crop.minY + p.y * z) }
                for q in (cam.own?.shelfPaper == false ? [] : cam.shelf) + (cam.own?.paper == false ? [] : [cam.sleeve]) { papers.addLines(between: q.map(at)); papers.closeSubpath() }
                var keep: CGPath = papers
                if let front = cam.front { var t = CGAffineTransform(a: z, b: 0, c: 0, d: z, tx: crop.minX, ty: crop.minY); keep = papers.subtracting(front.copy(using: &t)!) }
                wash.wash(c, CGSize(width: w, height: h), lamp: at(cam.lamp), keep: keep)
            }
            if !decor.plain { dress(cam, Room.of(name).mask, decor, crop) }
            return true
        }
        if !ok { return nil }
    }

    /// Changes the turntable's paint, the wood and the lamp light, point by point, on the already locked sheet.
    private func dress(_ cam: Camera, _ mask: String, _ decor: Decor, _ crop: CGRect) {
        // the person's photo has no mask: only the light changes, and only if they said where the light is
        let img = cam.own != nil ? nil : photo("mask-\(cam.name)-\(mask)").flatMap { CGImageSourceCreateImageAtIndex($0, 0, [kCGImageSourceShouldCache: false] as CFDictionary) }
        guard img != nil || cam.own?.light == true else { return }
        let mw = img?.width ?? 2, mh = img?.height ?? 2, none = Finish(id: "", title: "", gray: 0, tint: (1, 1, 1), swatch: 0)
        var marks = [UInt8](repeating: 0, count: mw * mh * 4)
        guard let c = CGContext(data: &marks, width: mw, height: mh, bitsPerComponent: 8, bytesPerRow: mw * 4, space: sRGB, bitmapInfo: bgra) else { return }
        if let img { c.draw(img, in: CGRect(x: 0, y: 0, width: mw, height: mh)) }
        let deck = Finish.of(decor.deck, Finish.decks), wood = Finish.of(decor.wood, Finish.woods), bright = Float(decor.bright) / 100, warm = Float(decor.warm) / 100, lit = bright != 0 || warm != 0
        let tone: (Float, Float, Float) = warm > 0 ? (0.04, -0.10, -0.38) : (-0.10, 0, 0.24), heat = abs(warm)
        let k = Float(cam.W / crop.width), x0 = Float(crop.minX), y0 = Float(crop.minY), lx = Float(cam.lamp.x), ly = Float(cam.lamp.y), zx = Float(mw) / Float(cam.W), zy = Float(mh) / Float(cam.H)
        let base = surface.baseAddress.assumingMemoryBound(to: UInt8.self), row = surface.bytesPerRow, w = w, h = h, strips = 24
        marks.withUnsafeBufferPointer { m in
            func soft(_ c: Float) -> Float { c < 0.8 ? c : 0.8 + 0.2 * (1 - exp((0.8 - c) / 0.2)) }
            func paint(_ r: inout Float, _ g: inout Float, _ b: inout Float, _ f: Finish, _ a: Float) {
                let l = 0.3 * r + 0.59 * g + 0.11 * b
                r += (soft((r + (l - r) * f.gray) * f.tint.0) - r) * a; g += (soft((g + (l - g) * f.gray) * f.tint.1) - g) * a; b += (soft((b + (l - b) * f.gray) * f.tint.2) - b) * a
            }
            DispatchQueue.concurrentPerform(iterations: strips) { n in
                for y in h * n / strips..<h * (n + 1) / strips {
                    let py = (Float(y) + 0.5 - y0) * k, my = min(Float(mh) - 1.001, max(0, py * zy - 0.5)), j = Int(my), fy = my - Float(j), dy = (py - ly) * (py - ly), line = base + y * row
                    for x in 0..<w {
                        let px = (Float(x) + 0.5 - x0) * k, mx = min(Float(mw) - 1.001, max(0, px * zx - 0.5)), i = Int(mx), fx = mx - Float(i), at = (j * mw + i) * 4
                        func mark(_ o: Int) -> Float {
                            let a = Float(m[at + o]), b = Float(m[at + 4 + o]), c = Float(m[at + mw * 4 + o]), d = Float(m[at + mw * 4 + 4 + o])
                            return (a + (b - a) * fx + (c + (d - c) * fx - a - (b - a) * fx) * fy) / 255
                        }
                        let isDeck = deck == nil ? 0 : mark(2), isWood = wood == nil ? 0 : mark(1)
                        guard lit || isDeck > 0 || isWood > 0 else { continue }
                        let q = line + x * 4
                        var b = Float(q[0]) / 255, g = Float(q[1]) / 255, r = Float(q[2]) / 255
                        if isDeck > 0 { paint(&r, &g, &b, deck ?? none, isDeck) }
                        if isWood > 0 { paint(&r, &g, &b, wood ?? none, isWood) }
                        if lit { // the light falls off with distance and doesn't reach outside the window
                            let f = (1 - mark(0)) / (1 + ((px - lx) * (px - lx) + dy) / 384_400), t = heat * min(1, f * 1.15)
                            if warm < 0 { let l = 0.3 * r + 0.59 * g + 0.11 * b, u = 0.5 * t; r += (l - r) * u; g += (l - g) * u; b += (l - b) * u } // cold light takes the orange away
                            r *= 1 + tone.0 * t; g *= 1 + tone.1 * t; b *= 1 + tone.2 * t
                            if bright < 0 { let d = 1 + bright * 0.62 * f; r *= d; g *= d; b *= d }
                            else if bright > 0 { let u = bright * 0.75 * f; r = min(1, r); g = min(1, g); b = min(1, b); r = 1 - (1 - r) * (1 - r * u); g = 1 - (1 - g) * (1 - g * u); b = 1 - (1 - b) * (1 - b * u) }
                            let m = min(1, 3 * t); r += (soft(r) - r) * m; g += (soft(g) - g) * m; b += (soft(b) - b) * m
                        }
                        q[0] = UInt8(min(255, max(0, b * 255 + 0.5))); q[1] = UInt8(min(255, max(0, g * 255 + 0.5))); q[2] = UInt8(min(255, max(0, r * 255 + 0.5)))
                    }
                }
            }
        }
    }

    /// Cutout in screen pixels, to give the covers and the pin the photo's real light.
    func region(_ r: CGRect) -> CGImage? {
        let x = Int(r.minX), y = Int(r.minY), rw = Int(r.width), rh = Int(r.height)
        guard rw > 0, rh > 0, let c = CGContext(data: nil, width: rw, height: rh, bitsPerComponent: 8, bytesPerRow: rw * 4, space: sRGB, bitmapInfo: bgra), let out = c.data else { return nil }
        surface.lock(options: .readOnly, seed: nil); defer { surface.unlock(options: .readOnly, seed: nil) }
        let x0 = max(0, x), n = min(w, x + rw) - x0
        guard n > 0 else { return nil }
        for row in max(0, -y)..<max(max(0, -y), min(rh, h - y)) {
            memcpy(out + row * rw * 4 + (x0 - x) * 4, surface.baseAddress + (y + row) * surface.bytesPerRow + x0 * 4, n * 4)
        }
        return c.makeImage()
    }
}

// MARK: - Baked pieces

/// Text printed on the cover: title, artist, album.
struct Card: Equatable { var title = "", artist = "", album = "" }

struct Painter {
    let cam: Camera, plate: Plate
    /// Photo pixel → window point → screen pixel.
    let k: CGFloat, origin: CGPoint, scale: CGFloat, scene: String, bright: Int
    var px: CGFloat { k * scale }
    func toPx(_ p: CGPoint) -> CGPoint { CGPoint(x: (p.x * k + origin.x) * scale, y: (p.y * k + origin.y) * scale) }
    func toPx(_ r: CGRect) -> CGRect { let o = toPx(r.origin); return CGRect(x: o.x, y: o.y, width: r.width * px, height: r.height * px) }
    func frame(_ boxPx: CGRect) -> CGRect { CGRect(x: boxPx.minX / scale, y: boxPx.minY / scale, width: boxPx.width / scale, height: boxPx.height / scale) }

    /// The cover is multiplied by the photo's white paper: it inherits the real light.
    func cover(_ art: CGImage?, _ quad: [CGPoint], card: Card? = nil) -> (IOSurface, CGRect)? {
        let q = quad.map(toPx), xs = q.map(\.x), ys = q.map(\.y)
        if let own = cam.own, case let paper = card == nil ? own.shelfPaper : own.paper, !paper || Quad.skewed(q) { return poster(art, q, card: card, paper: paper) }
        let exact = CGRect(x: xs.min()!, y: ys.min()!, width: xs.max()! - xs.min()!, height: ys.max()! - ys.min()!), box = exact.integral
        let img = sheet(Int(box.width), Int(box.height)) { c in
            c.translateBy(x: -box.minX, y: -box.minY)
            c.saveGState(); c.path(q); c.clip()
            if let art { c.put(art, exact) } else { fallback(c, exact) }
            if let light = plate.region(box) { c.setBlendMode(.multiply); c.put(light, box); c.setBlendMode(.normal) }
            if let card { print(card, c, exact) }
            c.path(q); c.setStrokeColor(rgba(60, 50, 40, 0.18)); c.setLineWidth(4 * px); c.strokePath()
            c.restoreGState()
            if card != nil, let front = cam.front {
                var t = CGAffineTransform(a: px, b: 0, c: 0, d: px, tx: origin.x * scale, ty: origin.y * scale)
                c.setBlendMode(.clear); c.addPath(front.copy(using: &t)!); c.fillPath()
            }
        }
        return img.map { ($0, box) }
    }

    func fallback(_ c: CGContext, _ r: CGRect) {
        c.saveGState(); c.translateBy(x: r.minX, y: r.minY); c.scaleBy(x: r.width, y: r.height)
        c.drawLinearGradient(gradient([(0, hex(0xc9643f)), (0.48, hex(0xc9643f)), (0.483, hex(0x7c3527)), (0.7, hex(0x7c3527)), (0.703, hex(0x45242a)), (1, hex(0x45242a))]),
                             start: .init(x: 0.4, y: 0), end: .init(x: 0.6, y: 1), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        c.setFillColor(hex(0xf0c27a)); c.fillEllipse(in: CGRect(x: 0.53, y: 0.19, width: 0.3, height: 0.3)); c.restoreGState()
    }

    func print(_ card: Card, _ c: CGContext, _ r: CGRect) {
        guard !card.title.isEmpty else { return }
        let ink = { (a: CGFloat) in rgba(10, 6, 4, a) }
        let g = cam.front != nil ? gradient([(0.28, ink(0)), (0.52, ink(0.55)), (0.8, ink(0.86)), (1, ink(0.86))]) : gradient([(0.45, ink(0)), (0.7, ink(0.55)), (1, ink(0.86))])
        c.drawLinearGradient(g, start: CGPoint(x: 0, y: r.minY), end: CGPoint(x: 0, y: r.maxY), options: [])
        let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true); defer { NSGraphicsContext.current = old }
        for l in lines(card, r) { l.text.draw(with: l.frame, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine]) }
    }
    /// Each line printed on the cover, in pixels: 0 title, 1 artist, 2 album.
    private func lines(_ card: Card, _ r: CGRect) -> [(id: Int, text: NSAttributedString, frame: CGRect, pt: CGFloat)] {
        // on a cover of another size, the type follows along
        let fit = cam.own == nil ? 1 : r.width / (self.px * (cam.tall ? 692 : 604)), px = self.px * (abs(fit - 1) < 0.05 ? 1 : min(1.6, max(0.4, fit)))
        let width = r.width - 80 * px; var y = r.maxY - (cam.front != nil ? 162 : 36) * px, out: [(id: Int, text: NSAttributedString, frame: CGRect, pt: CGFloat)] = []
        func line(_ id: Int, _ s: String, _ size: CGFloat, _ least: CGFloat, _ weight: NSFont.Weight, _ alpha: CGFloat, _ height: CGFloat, _ lines: CGFloat, _ gap: CGFloat) {
            guard !s.isEmpty else { return }
            let pt = max(size * px, least * scale), p = NSMutableParagraphStyle(), h = (pt * height).rounded()
            p.minimumLineHeight = h; p.maximumLineHeight = h
            let t = NSAttributedString(string: s, attributes: [.font: NSFont.systemFont(ofSize: pt, weight: weight), .paragraphStyle: p, .kern: weight == .bold ? -0.018 * pt : 0,
                                                               .foregroundColor: NSColor(srgbRed: 1, green: 0.965, blue: 0.918, alpha: alpha)])
            let need = min(h * lines, ceil(t.boundingRect(with: CGSize(width: width, height: 1e4), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine]).height))
            y -= need; out.append((id, t, CGRect(x: r.minX + 40 * px, y: y, width: width, height: need), pt)); y -= gap * px
        }
        line(2, card.album, 25, 10, .regular, 0.68, 1.3, 1, 0)
        line(1, card.artist, 30, 11, .medium, 0.9, 1.25, 2, 8)
        line(0, card.title, 44, 14, .bold, 1, 1.16, 2, 0)
        return out
    }
    /// Where the words are in the window, one box per line of text, and the underline height of each.
    func words(on quad: [CGPoint], _ card: Card) -> [(id: Int, rows: [CGRect], under: [CGFloat], thick: CGFloat)] {
        let q = quad.map(toPx), xs = q.map(\.x), ys = q.map(\.y), z = Quad.size(q), bent = cam.own != nil && Quad.skewed(q) ? Quad.warp(q) : nil, r = bent != nil ? CGRect(origin: .zero, size: z) : CGRect(x: xs.min()!, y: ys.min()!, width: xs.max()! - xs.min()!, height: ys.max()! - ys.min()!)
        return lines(card, r).map { l in
            let store = NSTextStorage(attributedString: l.text), m = NSLayoutManager(), box = NSTextContainer(size: CGSize(width: l.frame.width, height: l.frame.height + 1))
            box.lineFragmentPadding = 0; box.lineBreakMode = .byTruncatingTail; m.addTextContainer(box); store.addLayoutManager(m); m.ensureLayout(for: box)
            var rows: [CGRect] = [], under: [CGFloat] = []
            m.enumerateLineFragments(forGlyphRange: m.glyphRange(for: box)) { whole, used, _, range, _ in
                let base = l.frame.minY + whole.minY + m.location(forGlyphAt: range.location).y + l.pt * 0.13
                let row = CGRect(x: l.frame.minX + used.minX, y: l.frame.minY + whole.minY, width: used.width, height: whole.height)
                if let bent { // cover in perspective: the box that covers the line
                    let b = Quad.box(Quad.of(row).map { bent(CGPoint(x: $0.x / z.width, y: $0.y / z.height)) }); rows.append(self.frame(b)); under.append(b.maxY / self.scale); return
                }
                rows.append(self.frame(row)); under.append(base / self.scale)
            }
            return (l.id, rows, under, max(1, l.pt * 0.055 / scale))
        }
    }

    var dim: CGColor { Room.of(scene).shade ?? rgba(0, 0, 0, 0.05) }

    /// Everything that spins: soft vinyl reflections and the label with the cover, with a feathered edge.
    func disc(_ art: CGImage?) -> IOSurface? {
        let N = min(720, max(160, Int(2 * cam.a * px))), n = CGFloat(N), mid = CGPoint(x: n / 2, y: n / 2), clear = rgba(0, 0, 0, 0), solid = rgba(0, 0, 0)
        func mask(_ c: CGContext, _ stops: [(CGFloat, CGColor)], _ center: CGPoint, _ r: CGFloat) {
            c.setBlendMode(.destinationIn)
            c.drawRadialGradient(gradient(stops), startCenter: center, startRadius: 0, endCenter: center, endRadius: r, options: .drawsAfterEndLocation)
            c.setBlendMode(.normal)
        }
        let L = Int(n * 0.354), l = CGFloat(L), lm = CGPoint(x: l / 2, y: l / 2)
        let label = bitmap(L, L) { c in
            if let art { c.put(art, CGRect(x: 0, y: 0, width: l, height: l)) }
            else { for (r, f) in [(0.5, 0x7c3527), (0.3, 0xc9643f), (0.14, 0xf0c27a)] as [(CGFloat, Int)] { c.setFillColor(hex(f)); c.fillEllipse(in: CGRect(x: lm.x - r * l, y: lm.y - r * l, width: 2 * r * l, height: 2 * r * l)) } }
            c.setFillColor(dim); c.fill(CGRect(x: 0, y: 0, width: l, height: l))
            if bright < 0 { c.setFillColor(rgba(0, 0, 0, CGFloat(-bright) / 100 * 0.3)); c.fill(CGRect(x: 0, y: 0, width: l, height: l)) }
            mask(c, [(0, solid), (0.86, solid), (1, clear)], lm, l / 2)
        }
        let warm = { (a: CGFloat) in rgba(255, 240, 220, a) }
        return sheet(N, N) { c in
            CGContextDrawConicGradient(c, gradient([(0, warm(0)), (0.06, warm(0.07)), (0.13, warm(0)), (0.4, warm(0)), (0.49, warm(0.05)), (0.57, warm(0)), (0.76, warm(0)), (0.82, warm(0.04)), (0.9, warm(0)), (1, warm(0))]), mid, 0)
            mask(c, [(0, clear), (0.4, clear), (0.46, solid), (0.88, solid), (0.95, clear), (1, clear)], mid, n / 2)
            c.blob(mid, n * 0.21, n * 0.21, gradient([(0, hex(0x15100d)), (0.82, hex(0x15100d)), (0.9, hex(0x15100d, 0.55)), (1, hex(0x15100d, 0))]))
            if let label { c.put(label, CGRect(x: mid.x - l / 2, y: mid.y - l / 2, width: l, height: l)) }
        }
    }

    /// Center pin: cut out of the photo along its exact outline, with the shadow the spinning label would hide.
    func spindle() -> (IOSurface, CGRect)? {
        let (l, t, r, b) = cam.pin, w = r - l, h = b - t, m = (l + r) / 2
        let box = toPx(CGRect(x: l - w * 2.6, y: t - 4, width: w * 4.8, height: h + w * 0.7)).integral
        let img = sheet(Int(box.width), Int(box.height)) { c in
            c.translateBy(x: -box.minX + origin.x * scale, y: -box.minY + origin.y * scale); c.scaleBy(x: px, y: px)
            let ink = { (a: CGFloat) in rgba(12, 6, 3, a) }
            c.blob(CGPoint(x: m - w * 0.95, y: b - w * 0.2), w * 1.6, w * 0.27, gradient([(0, ink(0.6)), (0.45, ink(0.36)), (1, ink(0))]))
            c.blob(CGPoint(x: m, y: b - w * 0.1), w * 0.95, w * 0.36, gradient([(0, ink(0.85)), (0.5, ink(0.7)), (0.72, ink(0.3)), (1, ink(0))]))
            let p = CGMutablePath()
            p.move(to: CGPoint(x: l + 0.4, y: b - w * 0.12)); p.addLine(to: CGPoint(x: l + 0.4, y: t + h * 0.36))
            p.addCurve(to: CGPoint(x: m, y: t + 0.4), control1: CGPoint(x: l + 0.4, y: t + h * 0.1), control2: CGPoint(x: m - w * 0.26, y: t + 0.4))
            p.addCurve(to: CGPoint(x: r - 0.4, y: t + h * 0.36), control1: CGPoint(x: m + w * 0.26, y: t + 0.4), control2: CGPoint(x: r - 0.4, y: t + h * 0.1))
            p.addLine(to: CGPoint(x: r - 0.4, y: b - w * 0.12)); p.addQuadCurve(to: CGPoint(x: l + 0.4, y: b - w * 0.12), control: CGPoint(x: m, y: b + w * 0.1))
            c.addPath(p); c.clip()
            if cam.own?.steel == true { c.drawLinearGradient(gradient([(0, hex(0x5d5852)), (0.35, hex(0xf2ede4)), (0.6, hex(0x9b958d)), (1, hex(0x45413c))]), start: CGPoint(x: l, y: 0), end: CGPoint(x: r, y: 0), options: []) }
            else if let bit = plate.region(box) { c.put(bit, CGRect(x: (box.minX / scale - origin.x) / k, y: (box.minY / scale - origin.y) / k, width: box.width / px, height: box.height / px)) }
            c.drawLinearGradient(gradient([(0, ink(0)), (1, ink(0.5))]), start: CGPoint(x: 0, y: b - h * 0.4), end: CGPoint(x: 0, y: b), options: .drawsAfterEndLocation)
        }
        return img.map { ($0, box) }
    }
}

// MARK: - Arm: 3D geometry projected onto the photo's camera

struct Arm {
    static let h: CGFloat = 0.05, L: CGFloat = 1.25
    let cam: Camera, p: CGPoint, D: CGFloat, dir: CGFloat

    init(_ V: Camera) {
        cam = V
        let w0 = 1 - V.k2 * Arm.h, Z = ((V.hole.y - V.cy) * w0 + V.e * Arm.h) / (V.b + (V.hole.y - V.cy) * V.k)
        p = CGPoint(x: ((V.hole.x - V.cx) * (w0 - V.k * Z) - V.d * Z) / V.a, y: Z)
        D = hypot(p.x, p.y); dir = atan2(-p.y, -p.x)
    }
    func angle(radius r: CGFloat) -> CGFloat { dir - acos((D * D + Arm.L * Arm.L - r * r) / (2 * D * Arm.L)) }

    /// The metal of the turned parts: the color comes from where each point faces (90 is the ceiling, 0 is the viewer).
    struct Metal {
        let stops: [(CGFloat, CGFloat, CGFloat, CGFloat)], face: (CGColor, CGColor), edge: CGColor
        func tone(_ deg: CGFloat, _ tilt: CGFloat) -> CGColor {
            let d = deg > 270 ? deg - 360 : deg, i = max(1, stops.firstIndex { $0.0 >= d } ?? stops.count - 1), a = stops[i - 1], b = stops[i], t = min(1, max(0, (d - a.0) / (b.0 - a.0))), k = 1 - min(0.3, max(-0.1, tilt * 0.5))
            return rgba((a.1 + (b.1 - a.1) * t) * k, (a.2 + (b.2 - a.2) * t) * k, (a.3 + (b.3 - a.3) * t) * k)
        }
        static let steel = Metal(stops: [(-90, 40, 36, 33), (-45, 66, 58, 52), (-15, 120, 106, 94), (8, 62, 56, 52), (30, 92, 86, 81), (52, 190, 182, 173), (66, 250, 244, 234), (80, 206, 198, 189), (110, 142, 135, 128), (150, 84, 79, 75), (270, 40, 36, 33)], face: (hex(0xb5ada3), hex(0x5a544e)), edge: hex(0xf3ebdf, 0.75))
    }

    /// Draws only the area the arm takes up. Returns the sheet and where it goes, in photo pixels.
    func paint(angle: CGFloat, raised: CGFloat, px R: CGFloat, scene: String) -> (IOSurface, CGRect)? {
        let V = cam, ends = [(-0.3, -0.04, 0.12), (-0.3, -0.04, 0), (1.3, 0.1, 0.16), (1.3, 0.1, 0), (1.3, -0.06, 0.16), (1.3, -0.06, 0), (0.72, 0.12, 0.12), (0.72, 0.12, 0)] as [(CGFloat, CGFloat, CGFloat)]
        let far = ends.map { V.at(p.x + $0.0 * cos(angle) + $0.1 * sin(angle), p.y + $0.0 * sin(angle) - $0.1 * cos(angle), $0.2) }, m: CGFloat = 34
        let x0 = far.map(\.x).min()! - m, y0 = far.map(\.y).min()! - m, x1 = far.map(\.x).max()! + m * 1.6, y1 = far.map(\.y).max()! + m * 1.6
        let r = CGRect(x: (x0 * R).rounded(.down) / R, y: (y0 * R).rounded(.down) / R, width: ceil((x1 - x0) * R) / R, height: ceil((y1 - y0) * R) / R)
        let out = sheet(Int((r.width * R).rounded()), Int((r.height * R).rounded())) { g in
            let whole = CGRect(x: 0, y: 0, width: Int(r.width * R), height: Int(r.height * R))
            g.saveGState()
            g.scaleBy(x: R, y: R); g.translateBy(x: -r.minX, y: -r.minY); g.setLineJoin(.round); g.setLineCap(.round)
            let c = cos(angle), n = sin(angle), lift = raised * 0.075, T = V.a * 0.031, H = Arm.h, L = Arm.L
            // u: along the arm; v: towards the outside of the record
            func P(_ u: CGFloat, _ v: CGFloat, _ h: CGFloat) -> CGPoint { V.at(p.x + u * c + v * n, p.y + u * n - v * c, h + lift * max(0, u) / L) }
            func line(_ pts: [CGPoint], _ width: CGFloat, _ color: Int, _ dy: CGFloat = 0) {
                g.setStrokeColor(hex(color)); g.setLineWidth(width); g.beginPath(); g.addLines(between: pts.map { CGPoint(x: $0.x, y: $0.y + dy) }); g.strokePath()
            }
            func poly(_ pts: [CGPoint], _ color: Int) { g.setFillColor(hex(color)); g.path(pts); g.fillPath() }
            var path: [(CGFloat, CGFloat)] = [] // straight, with a gentle curve before the cartridge
            for i in 0...24 { let u = CGFloat(i) / 24 * 1.04, q = max(0, (u - 0.72) / 0.32); path.append((u, 0.085 * min(1, u / 0.72) - 0.03 * q * q)) }
            // shadow on the record and the tabletop: the shape stays outside the image and only the shadow falls inside
            func drop(_ u: CGFloat, _ v: CGFloat, _ along: CGFloat) -> CGPoint {
                let q = P(u, v, 0); return CGPoint(x: q.x + 11 + 13 * raised, y: q.y + 5 + 9 * raised + lift * V.e * along)
            }
            let shadow = path.map { drop($0.0, $0.1, $0.0 / L) }
            g.saveGState(); g.setShadow(offset: CGSize(width: 4000, height: 0), blur: (7 + 12 * raised) * R, color: rgba(0, 0, 0, 0.6)); g.translateBy(x: -4000 / R, y: 0)
            line(shadow, T * 0.95, 0); line([shadow[24], drop(L, 0, 1)], T * 2, 0)
            g.restoreGState()
            func steel(_ pts: [CGPoint], _ w: CGFloat) {
                line(pts, w, 0x24211f); line(pts, w * 0.8, 0x8d8780, -w * 0.03); line(pts, w * 0.42, 0xc9c2b8, -w * 0.14); line(pts, w * 0.13, 0xfff7ea, -w * 0.24)
            }
            /// Turned part: rings around the arm's axis, from farthest to nearest. `lathe` takes where each ring goes and its radius.
            func lathe(_ prof: [(u: CGFloat, r: CGFloat)], _ metal: Arm.Metal) {
                let N = 48
                func ring(_ q: (u: CGFloat, r: CGFloat)) -> [CGPoint] { (0..<N).map { let t = CGFloat($0) / CGFloat(N) * 2 * .pi; return P(q.u, q.u * 0.118 + q.r * cos(t), H + q.r * sin(t)) } }
                for (x, y) in zip(prof, prof.dropFirst()) {
                    let a = ring(x), b = ring(y), tilt = (x.r - y.r) / max(0.004, y.u - x.u) // a cone faces forward and catches less ceiling
                    for i in 0..<N {
                        let j = (i + 1) % N, q = [a[i], b[i], b[j], a[j]]
                        guard (q[1].x - q[0].x) * (q[3].y - q[0].y) - (q[1].y - q[0].y) * (q[3].x - q[0].x) > 0 || hypot(q[1].x - q[0].x, q[1].y - q[0].y) < 0.01 else { continue } // facing away
                        let color = metal.tone((CGFloat(i) + 0.5) / CGFloat(N) * 360, tilt); g.setFillColor(color); g.setStrokeColor(color); g.setLineWidth(0.7); g.path(q); g.drawPath(using: .fillStroke)
                    }
                }
                if let e = prof.last { // the front face, with the thread of light on its edge
                    let p = ring(e), box = Quad.box(p); g.saveGState(); g.path(p); g.clip(); g.drawLinearGradient(gradient([(0, metal.face.0), (1, metal.face.1)]), start: CGPoint(x: box.minX, y: box.minY), end: CGPoint(x: box.maxX, y: box.maxY), options: []); g.restoreGState()
                    g.path(p); g.setStrokeColor(metal.edge); g.setLineWidth(T * 0.09); g.strokePath()
                }
            }
            // the flange is fixed to the column: the arm grows out of it, and no part is left loose on the other side
            lathe([(-0.012, 0.043), (0.022, 0.043), (0.03, 0.038)], .steel); lathe([(0.03, 0.027), (0.05, 0.027), (0.14, 0.0175)], .steel)
            steel(path.filter { $0.0 > 0.12 }.map { P($0.0, $0.1, H) }, T)
            // head: a metal blade carrying the golden cartridge underneath
            let a0 = path[24], tip = (L + 0.035, CGFloat(-0.012)), dx = tip.0 - a0.0, dy = tip.1 - a0.1, len = hypot(dx, dy), ux = dx / len, uy = dy / len
            func slab(_ from: CGFloat, _ to: CGFloat, _ w0: CGFloat, _ w1: CGFloat, _ low: CGFloat, _ high: CGFloat, _ lid: [(CGFloat, CGColor)], _ side: (Int, Int), _ edge: CGColor) {
                func face(_ z: CGFloat) -> [CGPoint] { [(from, w0), (to, w1), (to, -w1), (from, -w0)].map { P(a0.0 + ux * $0.0 - uy * $0.1, a0.1 + uy * $0.0 + ux * $0.1, z) } }
                func fill(_ q: [CGPoint], _ c: [(CGFloat, CGColor)], _ a: CGPoint, _ b: CGPoint) { g.saveGState(); g.path(q); g.clip(); g.drawLinearGradient(gradient(c), start: a, end: b, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]); g.restoreGState() }
                let t = face(H + high), d = face(H + low)
                for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0)].sorted(by: { t[$0.0].y + t[$0.1].y < t[$1.0].y + t[$1.1].y }) { let m = CGPoint(x: (t[i].x + t[j].x) / 2, y: (t[i].y + t[j].y) / 2), n = CGPoint(x: (d[i].x + d[j].x) / 2, y: (d[i].y + d[j].y) / 2); fill([t[i], t[j], d[j], d[i]], [(0, hex(side.0)), (1, hex(side.1))], m, n) }
                fill(t, lid, t[0], t[2]); g.setLineWidth(T * 0.1); g.setStrokeColor(edge); g.beginPath(); g.addLines(between: [t[0], t[1], t[2]]); g.strokePath()
            }
            line([P(L, 0, H - 0.012), P(L, 0, 0.002)], T * 0.2, 0xe8dfd0)
            slab(len * 0.42, len * 0.97, 0.027, 0.027, -0.022, 0.006, [(0, hex(0xc49a4c)), (1, hex(0x8a6a30))], (0xb58c42, 0x4d3a1b), hex(0xffe6ae, 0.5))
            slab(-0.012, len, 0.02, 0.036, 0.006, 0.013, [(0, hex(0xe9e2d7)), (0.35, hex(0xa29a90)), (0.6, hex(0xcdc5ba)), (1, hex(0x8b847b))], (0x8d867d, 0x4a4540), hex(0xfff7ea, 0.8))
            for u in [0.45, 0.72] as [CGFloat] { let p = P(a0.0 + dx * u, a0.1 + dy * u, H + 0.014), q = P(a0.0 + dx * u, a0.1 + dy * u + 0.009, H + 0.014), w = max(0.9, hypot(q.x - p.x, q.y - p.y)); g.setFillColor(hex(0x3a3632)); g.fillEllipse(in: CGRect(x: p.x - w * 1.2, y: p.y - w * 0.8, width: w * 2.4, height: w * 1.6)) }
            line([P(L - 0.02, 0.034, H + 0.012), P(L - 0.005, 0.07, H + 0.016), P(L, 0.09, H + 0.03)], T * 0.24, 0xd8cdbd)
            g.restoreGState()
            // scene light on the metal
            if let d = Room.of(scene).shade { g.setBlendMode(.sourceAtop); g.setFillColor(d); g.fill(whole) }
        }
        return out.map { ($0, r) }
    }
}
