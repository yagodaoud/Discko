import AppKit

// MARK: - Clima: neve, poeira e chuva na janela

/// Um azulejo de 512 pontos que emenda nele mesmo, repetido em três profundidades que deslizam em ritmos diferentes.
/// Quem anima é a placa de vídeo: o app não desenha nada por quadro. `pc/sala/src/ar.rs` faz a mesma conta.
final class Air: CALayer {
    /// Lado do azulejo em pixels da foto, segundos por volta, opacidade, balanço para os lados e segundos do balanço.
    private struct Depth { let side, lap, alpha, sway, beat: CGFloat }
    private static let depths: [String: [Depth]] = [
        "neve": [Depth(side: 430, lap: 17, alpha: 0.5, sway: 14, beat: 7), Depth(side: 760, lap: 16, alpha: 0.72, sway: 26, beat: 9), Depth(side: 1350, lap: 15, alpha: 0.5, sway: 44, beat: 11)],
        "chuva": [Depth(side: 420, lap: 0.62, alpha: 0.34, sway: 0, beat: 1), Depth(side: 700, lap: 0.7, alpha: 0.42, sway: 0, beat: 1)],
        "poeira": [Depth(side: 620, lap: -75, alpha: 0.34, sway: 30, beat: 19), Depth(side: 1050, lap: -90, alpha: 0.42, sway: 46, beat: 23), Depth(side: 1900, lap: -100, alpha: 0.2, sway: 70, beat: 29)],
    ]
    private var kind = "", tile: IOSurface?
    private let slope = Still()
    override func action(forKey event: String) -> CAAction? { nil }
    override init() { super.init(); addSublayer(slope); isHidden = true }
    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { nil }

    func set(_ kind: String, _ size: CGSize, k: CGFloat, glass: (IOSurface, CGRect)?, since t0: Double) {
        slope.sublayers?.forEach { $0.removeFromSuperlayer() }
        guard let all = Self.depths[kind], size.width > 1 else { isHidden = true; mask = nil; tile = nil; self.kind = ""; return }
        if kind != self.kind { tile = Self.draw(kind); self.kind = kind }
        isHidden = false; frame = CGRect(origin: .zero, size: size); masksToBounds = true
        if let (pic, r) = glass { let m = Still(); m.contents = pic; m.frame = r; mask = m } else { mask = nil }
        slope.bounds = bounds; slope.position = CGPoint(x: bounds.midX, y: bounds.midY); slope.setAffineTransform(CGAffineTransform(rotationAngle: kind == "chuva" ? 0.12 : 0))
        let still = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion, out = kind == "chuva" ? 0.12 * max(size.width, size.height) : 0
        for d in all {
            let side = d.side * k, sway = d.sway * k, host = Still(); host.opacity = Float(d.alpha); host.anchorPoint = .zero; slope.addSublayer(host)
            for x in 0..<Int(ceil((size.width + 2 * (sway + out)) / side)) { for y in 0..<Int(ceil((size.height + 2 * out) / side)) + 1 {
                let t = Still(); t.contents = tile; t.frame = CGRect(x: CGFloat(x) * side - sway - out, y: CGFloat(y - 1) * side - out, width: side, height: side); host.addSublayer(t)
            } }
            guard !still else { continue }
            func go(_ key: String, _ from: CGFloat, _ to: CGFloat, _ time: CGFloat, back: Bool) {
                let a = CABasicAnimation(keyPath: key); a.fromValue = from; a.toValue = to; a.duration = Double(time); a.beginTime = t0; a.autoreverses = back; a.repeatCount = .infinity; a.isRemovedOnCompletion = false
                a.timingFunction = .init(name: back ? .easeInEaseOut : .linear); a.preferredFrameRateRange = CAFrameRateRange(minimum: 24, maximum: 60, preferred: 30); host.add(a, forKey: key)
            }
            go("transform.translation.y", d.lap > 0 ? 0 : side, d.lap > 0 ? side : 0, abs(d.lap), back: false)
            if sway > 0 { go("transform.translation.x", -sway, sway, d.beat, back: true) }
            if kind == "poeira" { go("opacity", d.alpha * 0.45, d.alpha, d.beat * 0.4, back: true) }
        }
    }
    /// No descanso nada se mexe por baixo.
    func calm() { slope.sublayers?.forEach { $0.removeAllAnimations() } }

    private static func draw(_ kind: String) -> IOSurface? {
        let n = 512, tint: (Float, Float, Float) = kind == "poeira" ? (1, 0.88, 0.68) : kind == "chuva" ? (0.82, 0.9, 1) : (0.97, 0.985, 1)
        var a = [Float](repeating: 0, count: n * n), seed: UInt32 = 7
        func dice() -> Float { seed = seed &* 1_664_525 &+ 1_013_904_223; return Float(seed >> 8) / 16_777_216 }
        for _ in 0..<(kind == "neve" ? 46 : kind == "chuva" ? 40 : 34) {
            let x = dice() * 512, y = dice() * 512, s = dice(), p = 0.35 + 0.65 * dice()
            let rx: Float = kind == "neve" ? 1.6 + 3.6 * s * s : kind == "chuva" ? 1.1 : 1.1 + 2.6 * s * s, ry: Float = kind == "chuva" ? 28 + 46 * s : rx
            for j in Int(floor(y - ry))...Int(ceil(y + ry)) { for i in Int(floor(x - rx))...Int(ceil(x + rx)) {
                let u = abs(Float(i) - x) / rx, v = (Float(j) - y) / ry; var c: Float
                if kind == "chuva" { c = max(0, 1 - u) * max(0, 1 - abs(v)) * (0.5 + 0.5 * v) * 2 } // risco que afina para cima
                else { let t = min(1, max(0, (1 - (u * u + v * v).squareRoot()) / 0.7)); c = t * t * (3 - 2 * t) }
                c = min(1, c) * p; let o = (j & 511) * n + (i & 511); a[o] = max(a[o], c)
            } }
        }
        guard let s = surface(n, n) else { return nil }
        s.lock(options: [], seed: nil); defer { s.unlock(options: [], seed: nil) }
        let q = s.baseAddress.assumingMemoryBound(to: UInt8.self)
        for y in 0..<n { for x in 0..<n { let v = a[y * n + x] * 255, o = y * s.bytesPerRow + x * 4; q[o] = UInt8(v * tint.2); q[o + 1] = UInt8(v * tint.1); q[o + 2] = UInt8(v * tint.0); q[o + 3] = UInt8(v) } }
        return s
    }
    /// O vidro da janela como transparência, tirado do azul da máscara.
    static func glass(_ cam: Camera, _ mask: String) -> IOSurface? {
        guard let i = photo("mascara-\(cam.name)-\(mask)").flatMap({ decode($0, max: 1100) }), let s = sheet(i.width, i.height, { $0.put(i, CGRect(x: 0, y: 0, width: i.width, height: i.height)) }) else { return nil }
        s.lock(options: [], seed: nil); defer { s.unlock(options: [], seed: nil) }
        let q = s.baseAddress.assumingMemoryBound(to: UInt8.self)
        for y in 0..<s.height { for x in 0..<s.width { let o = y * s.bytesPerRow + x * 4, v = q[o]; q[o + 1] = v; q[o + 2] = v; q[o + 3] = v } }
        return s
    }
}
