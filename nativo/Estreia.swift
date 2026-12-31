import AppKit

// MARK: - Abertura: a agulha no disco, a escolha do app e o guia da conta

final class Intro: NSView, NSTextFieldDelegate {
    enum Page: Equatable { case hello, apps, guide(Int), done }
    private(set) var page: Page
    private weak var app: App?
    private let hero = Still(), shade = Still(), dust = CAEmitterLayer(), disc = Platter(), hiss = Crackle()
    private var stage = NSView(), field = NSTextField(), note = words("", 13, .medium, 0.8), records: [Record] = [], drawn = CGSize.zero
    private let leave: () -> Void
    override var isFlipped: Bool { true }

    init(_ a: App, frame: NSRect, page p: Page, leave: @escaping () -> Void) {
        app = a; page = p; self.leave = leave
        super.init(frame: frame)
        wantsLayer = true; autoresizingMask = [.width, .height]; appearance = NSAppearance(named: .darkAqua); layer?.backgroundColor = rgba(4, 8, 6); layer?.masksToBounds = true
        hero.contents = photo("agulha").flatMap { decode($0, max: Int(max(frame.width, frame.height * 16 / 9) * 2)) }; hero.contentsGravity = .resizeAspectFill; hero.masksToBounds = true
        shade.backgroundColor = rgba(3, 6, 5); shade.opacity = p == .hello ? 0 : 0.72
        let e = CAEmitterCell(); e.contents = bitmap(16, 16) { $0.blob(CGPoint(x: 8, y: 8), 8, 8, gradient([(0, rgba(255, 220, 170, 0.9)), (1, rgba(255, 220, 170, 0))])) }
        e.birthRate = 5; e.lifetime = 11; e.velocity = 9; e.velocityRange = 9; e.emissionRange = 2 * .pi; e.scale = 0.16; e.scaleRange = 0.14; e.alphaRange = 0.5; e.color = rgba(255, 255, 255, 0.34); e.alphaSpeed = -0.03
        dust.emitterShape = .rectangle; dust.emitterCells = [e]; dust.renderMode = .additive
        layer?.addSublayer(hero); layer?.addSublayer(shade); if !still { layer?.addSublayer(dust) }
        layer?.addSublayer(disc); addSubview(stage)
        if !still {
            let z = CABasicAnimation(keyPath: "transform.scale"); z.fromValue = 1.02; z.toValue = 1.13; z.duration = 26; z.autoreverses = true; z.repeatCount = .infinity; z.timingFunction = .init(name: .easeInEaseOut)
            z.preferredFrameRateRange = CAFrameRateRange(minimum: 24, maximum: 60, preferred: 60); hero.add(z, forKey: "zoom")
        }
        let f = CABasicAnimation(keyPath: "opacity"); f.fromValue = 0; f.duration = 2.2; f.timingFunction = .init(name: .easeOut); hero.add(f, forKey: "in")
        hiss.gain = 0.09; if p == .hello, NSApp.isActive { hiss.on = true } // aberto em segundo plano, fica mudo
    }
    required init?(coder: NSCoder) { nil }
    private var still: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    override func layout() {
        super.layout()
        guard bounds.size != drawn, bounds.width > 1 else { return }
        let first = drawn == .zero; drawn = bounds.size
        CATransaction.begin(); CATransaction.setDisableActions(true)
        hero.bounds = bounds; hero.position = CGPoint(x: bounds.midX, y: bounds.midY); shade.frame = bounds
        dust.frame = bounds; dust.emitterPosition = CGPoint(x: bounds.midX, y: bounds.height * 0.55); dust.emitterSize = CGSize(width: bounds.width, height: bounds.height * 0.7)
        CATransaction.commit(); build(first)
    }

    // MARK: Páginas

    func go(_ p: Page) {
        page = p; if p != .hello { hiss.on = false }
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = shade.presentation()?.opacity; a.duration = 0.7; shade.opacity = p == .hello ? 0 : 0.72; shade.add(a, forKey: "o")
        app?.introMoved(); build(true)
    }
    private func build(_ animated: Bool) {
        let old = stage, typed = field.stringValue; stage = Stage(frame: bounds); stage.wantsLayer = true; stage.autoresizingMask = [.width, .height]; addSubview(stage); records = []
        if animated, old.superview != nil, !old.subviews.isEmpty { NSAnimationContext.runAnimationGroup({ $0.duration = 0.28; old.animator().alphaValue = 0 }, completionHandler: { old.removeFromSuperview() }) } else { old.removeFromSuperview() }
        switch page {
        case .hello: hello()
        case .apps: apps()
        case .guide(let i): guide(i, typed)
        case .done: finish()
        }
        placeDisc(animated)
        guard animated else { return }
        for (i, v) in stage.subviews.enumerated() where !(v is Letter) { rise(v, 0.12 + Double(i) * 0.07 + (page == .hello ? 1.9 : 0)) }
    }
    private func rise(_ v: NSView, _ delay: Double, _ by: CGFloat = 26) {
        v.wantsLayer = true; guard let l = v.layer else { return }
        let o = CABasicAnimation(keyPath: "opacity"); o.fromValue = 0; o.duration = 0.6; o.beginTime = CACurrentMediaTime() + delay; o.fillMode = .backwards; o.timingFunction = .init(name: .easeOut); l.add(o, forKey: "rise.o")
        guard !still else { return }
        let m = CASpringAnimation(keyPath: "transform.translation.y"); m.fromValue = by; m.toValue = 0; m.stiffness = 90; m.damping = 17; m.duration = m.settlingDuration; m.beginTime = o.beginTime; m.fillMode = .backwards; l.add(m, forKey: "rise.y")
    }
    @discardableResult private func center(_ v: NSView, _ y: CGFloat) -> CGFloat { v.frame.origin = CGPoint(x: ((bounds.width - v.frame.width) / 2).rounded(), y: y.rounded()); stage.addSubview(v); return v.frame.maxY }

    private func hello() {
        // nome letra por letra, como a luz passando pelos sulcos
        let size = min(bounds.width * 0.17, bounds.height * 0.19), letters = "Discko".map { Letter(String($0), size) }, w = letters.reduce(0) { $0 + $1.advance }
        var x = (bounds.width - w) / 2; let y = bounds.height * 0.15
        for (i, l) in letters.enumerated() { l.frame.origin = CGPoint(x: x - l.pad, y: y); x += l.advance; stage.addSubview(l); rise(l, 0.7 + Double(i) * 0.11, 40) }
        center(GlassButton("Começar", main: true, size: 17) { [weak self] in self?.go(.apps) }, bounds.height * 0.83)
    }

    private func apps() {
        guard let app else { return }
        let p = app.player, all: [(String, String, Source, Int)] = [("Spotifast", "spotifast", p.fast, 0x3f9a63), ("Spotify", "spotify", p.official, 0x2b3a33), ("Apple Music", "music", p.apple, 0xc9404f), ("YouTube Music", "youtube", p.yt, 0xb82b2b)]
        let side = min(bounds.width / 5.8, bounds.height * 0.32), gap = side * 0.28, w = side * CGFloat(all.count) + gap * CGFloat(all.count - 1), t = words(tr("Onde você ouve música?"), max(22, min(46, bounds.width * 0.036)), .bold)
        center(t, bounds.height * 0.13); let y = max(t.frame.maxY + side * 0.55, bounds.height * 0.4)
        for (i, (name, id, s, color)) in all.enumerated() {
            let yt = s is YouTubeMusic, ready = yt || s.installed != nil, live = s.app != nil
            let pic = s.installed.map { NSWorkspace.shared.icon(forFile: $0.path) } ?? (yt ? NSImage(systemSymbolName: "play.circle.fill", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 64, weight: .regular)) : nil)
            let state = tr(live ? "Aberto agora" : s.installed != nil ? "Instalado" : yt ? "No navegador" : "Não instalado")
            let r = Record(side, name, pic, color, state: state, live: live) { [weak self] in self?.choose(id) }
            r.on = ready; r.frame.origin = CGPoint(x: ((bounds.width - w) / 2 + CGFloat(i) * (side + gap)).rounded(), y: y.rounded()); stage.addSubview(r); records.append(r)
        }
        let b = center(GlassButton("Detectar sozinho") { [weak self] in self?.choose("auto") }, min(bounds.height - 96, y + side + 100))
        center(words(tr("Dá pra trocar depois nos Ajustes."), 12, .regular, 0.5), b + 14)
    }
    func choose(_ id: String) {
        guard let app else { return }
        app.setPlayer(id)
        let known = Account.fromSpotifast != nil // o app do Spotifast serve aqui também
        if !app.account.on, id == "spotify" || id == "spotifast" && known { go(.guide(known ? 0 : 1)) } else { go(.done) }
    }

    /// 0: já existe um Client ID do Spotifast. 1 a 3: criar o app do zero.
    private func guide(_ step: Int, _ typed: String) {
        guard let app else { return }
        let tall = bounds.height > bounds.width, x = max(28, bounds.width * (tall ? 0.09 : 0.085)), w = min(560, bounds.width * (tall ? 0.82 : 0.44)), big = max(26, min(50, w * 0.088))
        var y = bounds.height * (tall ? 0.1 : 0.24)
        func add(_ v: NSView, _ gap: CGFloat) { v.frame.origin = CGPoint(x: x, y: y.rounded()); stage.addSubview(v); y = v.frame.maxY + gap }
        func row(_ v: [NSView], _ gap: CGFloat) { let r = Stage(frame: .zero); var a: CGFloat = 0, h: CGFloat = 0; for b in v { b.frame.origin = CGPoint(x: a, y: 0); a = b.frame.maxX + 12; h = max(h, b.frame.height); r.addSubview(b) }; r.frame.size = CGSize(width: a, height: h); add(r, gap) }
        add(words(step == 0 ? "SPOTIFY" : tr("PASSO %@ DE 3", step), 12, .bold, 0.55), 10)
        let title = ["Falta só entrar", "Crie seu app no Spotify", "Cole este endereço", "Cole o Client ID"][step]
        let body = ["Você já criou um app pro Spotifast, e ele serve aqui também. Entrar libera a fila e a busca. A senha fica no site do Spotify.",
                    "Cada pessoa usa o próprio app, de graça. No painel, clique em Create app e use o nome e a descrição que quiser. A conta precisa ser Premium.",
                    "No formulário, cole em Redirect URIs. Depois marque Web API, aceite os termos e salve.",
                    "Ele aparece na página do app que você acabou de criar. Não é senha, só identifica o app."][step]
        add(words(tr(title), big, .bold, 1, wrap: w), 14); add(words(tr(body), 16, .regular, 0.75, wrap: w), 28)
        func input(_ text: String) {
            let box = Stage(frame: CGRect(x: 0, y: 0, width: min(w, 400), height: 48)), g = pane(24); g.frame = box.bounds; box.addSubview(g)
            field = NSTextField(string: text); field.isBordered = false; field.drawsBackground = false; field.focusRingType = .none; field.font = .monospacedSystemFont(ofSize: 14, weight: .medium); field.textColor = .white
            field.placeholderString = "Client ID"; field.delegate = self; field.cell?.usesSingleLineMode = true; field.cell?.isScrollable = true; field.frame = CGRect(x: 20, y: 14, width: box.frame.width - 40, height: 20); box.addSubview(field); add(box, 20)
            DispatchQueue.main.async { [weak self] in guard let self else { return }; window?.makeFirstResponder(field) }
        }
        let enter = GlassButton("Entrar com o Spotify", main: true) { [weak self] in self?.enter() }
        switch step {
        case 1:
            row([GlassButton("Abrir o painel", main: true) { NSWorkspace.shared.open(URL(string: "https://developer.spotify.com/dashboard")!) }, GlassButton("Já abri") { [weak self] in self?.go(.guide(2)) }], 30)
        case 2:
            let box = Stage(frame: CGRect(x: 0, y: 0, width: min(w, 330), height: 48)), g = pane(24), u = words(Account.redirect, 14, .medium); u.font = .monospacedSystemFont(ofSize: 14, weight: .medium); u.sizeToFit(); g.frame = box.bounds; box.addSubview(g); u.frame.origin = CGPoint(x: 20, y: 15); box.addSubview(u); add(box, 20)
            var copy: GlassButton!; copy = GlassButton("Copiar", main: true) { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(Account.redirect, forType: .string); copy.title = tr("Copiado") }
            row([copy, GlassButton("Já colei e salvei") { [weak self] in self?.go(.guide(3)) }], 30)
        default:
            input(!typed.isEmpty ? typed : step == 0 ? Account.fromSpotifast ?? "" : app.account.client); row(step == 0 ? [enter, GlassButton("Usar outro app") { [weak self] in self?.field.stringValue = ""; self?.go(.guide(1)) }] : [enter], 18)
        }
        note = words(" ", 13, .medium, 0.85, wrap: w); note.frame.size.height = 36; if step == 0 || step == 3 { add(note, 6) }
        row([GlassButton("Voltar", size: 12) { [weak self] in self?.go(step < 2 ? .apps : .guide(step - 1)) }, GlassButton("Agora não", size: 12) { [weak self] in self?.go(.done) }], 0)
    }
    func enter() { app?.account.connect(field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)) }
    func control(_ c: NSControl, textView: NSTextView, doCommandBy s: Selector) -> Bool {
        if s == #selector(insertNewline) { enter(); return true }
        if s == #selector(cancelOperation) { go(.apps); return true }
        return false
    }
    /// A conta mudou: mostra o recado ou segue.
    func heard() {
        guard let app, case .guide = page else { return }
        if app.account.on { go(.done) } else { note.stringValue = tr(app.account.note) }
    }
    private func finish() {
        let t = words(tr("Bom som."), max(30, min(64, bounds.width * 0.05)), .bold); center(t, (bounds.height - t.frame.height) / 2)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.3) { [weak self] in self?.leave() }
    }
    func quiet() { hiss.on = false }

    /// O disco grande gira ao lado do guia, com o progresso em volta.
    private func placeDisc(_ animated: Bool) {
        let tall = bounds.height > bounds.width, d = tall ? bounds.width * 1.15 : bounds.height * 1.12, was = disc.presentation()?.position ?? disc.position, shown = disc.opacity > 0
        let there = tall ? CGPoint(x: bounds.midX, y: bounds.height * 1.02) : CGPoint(x: bounds.width * 0.98, y: bounds.midY), away = tall ? CGPoint(x: there.x, y: bounds.height + d) : CGPoint(x: bounds.width + d, y: there.y)
        var step = -1; if case .guide(let i) = page { step = i }
        if step >= 0 {
            disc.dress(d, icon: app?.player.official.installed.map { NSWorkspace.shared.icon(forFile: $0.path) }, color: 0x2b3a33, scale: window?.backingScaleFactor ?? 2, over: tall); disc.turn(!still); disc.progress(step == 0 ? 0.75 : CGFloat(step) / 4)
            disc.position = there; disc.opacity = 1; if animated, !still { spring(disc, "position", shown ? was : away, there, stiff: 34, damp: 12) }
        } else if shown {
            disc.position = away; disc.opacity = 0; let a = CABasicAnimation(keyPath: "position"); a.fromValue = was; a.duration = 0.6; a.timingFunction = .init(name: .easeIn); disc.add(a, forKey: "position")
            let o = CABasicAnimation(keyPath: "opacity"); o.fromValue = 1; o.duration = 0.6; disc.add(o, forKey: "o"); disc.turn(false)
        }
    }
    override func mouseDown(with e: NSEvent) {}
    override func scrollWheel(with e: NSEvent) {}
}

private final class Stage: NSView {
    override var isFlipped: Bool { true }
    override func hitTest(_ p: NSPoint) -> NSView? { let v = super.hitTest(p); return v === self || v is NSTextField && (v as? NSTextField)?.isEditable == false ? nil : v }
}
/// Uma letra do nome, com brilho quente.
private final class Letter: NSView {
    let pad: CGFloat, advance: CGFloat
    init(_ c: String, _ size: CGFloat) {
        pad = size * 0.3; let s = NSAttributedString(string: c, attributes: [.font: NSFont.systemFont(ofSize: size, weight: .bold), .foregroundColor: NSColor(srgbRed: 1, green: 0.95, blue: 0.88, alpha: 1)]), z = s.size(); advance = z.width - size * 0.03
        let box = CGSize(width: ceil(z.width + pad * 2), height: ceil(z.height + pad * 2)), p = pad; super.init(frame: CGRect(origin: .zero, size: box)); wantsLayer = true
        layer?.contents = sheet(Int(box.width * 2), Int(box.height * 2)) { g in
            g.scaleBy(x: 2, y: 2); g.setShadow(offset: .zero, blur: p * 2.2, color: rgba(255, 170, 90, 0.16))
            let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: g, flipped: true); s.draw(at: CGPoint(x: p, y: p)); NSGraphicsContext.current = old
        }
    }
    required init?(coder: NSCoder) { nil }
    override var isFlipped: Bool { true }
}

// MARK: - Disco e capa

/// Disco visto de cima: a foto fica parada, porque a luz não gira; só o rótulo roda.
final class Platter: CALayer {
    private let face = Still(), sheen = CAGradientLayer(), label = Still(), arc = CAShapeLayer()
    private var made: CGFloat = 0
    override init() {
        super.init(); opacity = 0
        arc.fillColor = nil; arc.strokeColor = Bar.amber.cgColor; arc.lineWidth = 3; arc.lineCap = .round; arc.opacity = 0
        for l in [face, sheen, label, arc] { addSublayer(l) }
        // luz do abajur nos sulcos: fica parada enquanto o disco gira
        let off = rgba(255, 190, 120, 0); sheen.type = .conic; sheen.startPoint = CGPoint(x: 0.5, y: 0.5); sheen.endPoint = CGPoint(x: 1, y: 0.5); sheen.masksToBounds = true
        sheen.colors = [off, off, rgba(170, 205, 195, 0.13), off, off, rgba(255, 190, 120, 0.26), off, off]; sheen.locations = [0, 0.05, 0.12, 0.2, 0.52, 0.61, 0.7, 1]
    }
    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { nil }
    override func action(forKey event: String) -> CAAction? { nil }
    func dress(_ d: CGFloat, icon: NSImage?, color: Int, scale: CGFloat, over: Bool = false) {
        guard d != made else { return }; made = d
        bounds = CGRect(x: 0, y: 0, width: d, height: d); face.frame = bounds; face.cornerRadius = d / 2; face.masksToBounds = true; sheen.frame = bounds; sheen.cornerRadius = d / 2
        let f = min(1840, Int(d * scale)), pic = photo("disco").flatMap { decode($0, max: 1024) }
        face.contents = sheet(f, f) { c in // a foto, um pouco mais clara
            let z = CGFloat(f), k = z / 921; if let pic { c.put(pic, CGRect(x: -51 * k, y: -51 * k, width: 1024 * k, height: 1024 * k)) }
            c.setBlendMode(.colorDodge); c.setFillColor(rgba(120, 112, 104)); c.fill(CGRect(x: 0, y: 0, width: z, height: z));
        }
        shadowPath = CGPath(ellipseIn: bounds, transform: nil); shadowOpacity = 0.6; shadowRadius = d * 0.04; shadowOffset = CGSize(width: 0, height: d * 0.02)
        let r = d * 0.366, n = Int(r * scale); label.bounds = CGRect(x: 0, y: 0, width: r, height: r); label.position = CGPoint(x: d / 2, y: d / 2); label.minificationFilter = .trilinear
        label.contents = sheet(n, n) { c in
            let b = CGRect(x: 0, y: 0, width: n, height: n), s = CGFloat(n); c.addEllipse(in: b); c.clip(); c.setFillColor(hex(color)); c.fill(b)
            c.setStrokeColor(rgba(255, 255, 255, 0.22)); c.setLineWidth(s * 0.006); c.strokeEllipse(in: b.insetBy(dx: s * 0.05, dy: s * 0.05))
            let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true)
            icon?.draw(in: CGRect(x: s * 0.36, y: s * 0.1, width: s * 0.28, height: s * 0.28), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            let t = NSAttributedString(string: "DISCKO", attributes: [.font: NSFont.systemFont(ofSize: s * 0.055, weight: .bold), .kern: s * 0.02, .foregroundColor: NSColor(white: 1, alpha: 0.8)]); t.draw(at: CGPoint(x: (s - t.size().width) / 2, y: s * 0.74)); NSGraphicsContext.current = old
            c.setFillColor(rgba(6, 6, 6)); c.fillEllipse(in: CGRect(x: s * 0.475, y: s * 0.475, width: s * 0.05, height: s * 0.05))
        }
        let ring = CGMutablePath(); ring.addArc(center: CGPoint(x: d / 2, y: d / 2), radius: d / 2 + 14, startAngle: over ? .pi : .pi / 2, endAngle: over ? .pi * 2 : .pi * 1.5, clockwise: false); arc.path = ring; arc.strokeEnd = 0
    }
    func progress(_ p: CGFloat) { let a = CABasicAnimation(keyPath: "strokeEnd"); a.fromValue = arc.presentation()?.strokeEnd ?? 0; a.duration = 0.9; a.timingFunction = .init(controlPoints: 0.3, 0.8, 0.2, 1); arc.strokeEnd = p; arc.opacity = 0.9; arc.add(a, forKey: "p") }
    private var turning = false, from = 0.0
    func turn(_ on: Bool) {
        guard on != turning else { return }; turning = on
        let now = (label.presentation()?.value(forKeyPath: "transform.rotation.z") as? Double) ?? from
        if on {
            let a = CABasicAnimation(keyPath: "transform.rotation.z"); a.fromValue = now; a.toValue = now + 2 * .pi; a.duration = 2.4; a.repeatCount = .infinity; a.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60); label.add(a, forKey: "spin")
        } else { // perde velocidade em vez de travar
            from = now + 0.7; label.setValue(from, forKeyPath: "transform.rotation.z"); let a = CABasicAnimation(keyPath: "transform.rotation.z"); a.fromValue = now; a.toValue = from; a.duration = 0.9; a.timingFunction = .init(name: .easeOut); label.add(a, forKey: "spin")
        }
    }
}

/// Um app de música como disco na capa. Com o mouse em cima, o disco sai e gira, e a capa inclina.
final class Record: NSView {
    private let disc = Platter(), sleeve = Still(), side: CGFloat, act: () -> Void
    private var inside = false
    var on = true { didSet { alphaValue = on ? 1 : 0.4 } }
    override var isFlipped: Bool { true }
    init(_ side: CGFloat, _ name: String, _ icon: NSImage?, _ color: Int, state: String, live: Bool, act: @escaping () -> Void) {
        self.side = side; self.act = act
        super.init(frame: CGRect(x: 0, y: 0, width: side, height: side + 66)); wantsLayer = true; layer?.masksToBounds = false
        disc.dress(side * 0.93, icon: icon, color: color, scale: 2); disc.position = rest; disc.opacity = 1; disc.zPosition = -side; layer?.addSublayer(disc)
        sleeve.frame = CGRect(x: 0, y: 0, width: side, height: side); sleeve.shadowPath = CGPath(rect: sleeve.bounds, transform: nil); sleeve.shadowOpacity = 0.65; sleeve.shadowRadius = side * 0.07; sleeve.shadowOffset = CGSize(width: 0, height: side * 0.05)
        let n = Int(side * 2), paper = photo("capa").flatMap { decode($0, max: min(1024, n)) }
        sleeve.contents = sheet(n, n) { c in
            let b = CGRect(x: 0, y: 0, width: n, height: n), s = CGFloat(n)
            c.addPath(CGPath(roundedRect: b, cornerWidth: s * 0.008, cornerHeight: s * 0.008, transform: nil)); c.clip(); if let paper { c.put(paper, b.insetBy(dx: -s * 0.006, dy: -s * 0.006)) }
            c.setBlendMode(.multiply); c.setFillColor(hex(color)); c.fill(b); c.setBlendMode(.softLight); c.drawLinearGradient(gradient([(0, rgba(255, 230, 190, 0.6)), (1, rgba(0, 0, 0, 0.55))]), start: .zero, end: CGPoint(x: s, y: s), options: []); c.setBlendMode(.normal)
            let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true); c.setShadow(offset: CGSize(width: 0, height: -s * 0.012), blur: s * 0.04, color: rgba(0, 0, 0, 0.5))
            icon?.draw(in: CGRect(x: s * 0.31, y: s * 0.31, width: s * 0.38, height: s * 0.38), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil); NSGraphicsContext.current = old
        }
        layer?.addSublayer(sleeve)
        let t = words(name, max(12, min(18, side * 0.085)), .semibold), u = words((live ? "● " : "") + state, max(10, min(13, side * 0.058)), .medium, 0.6); if live { u.textColor = NSColor(srgbRed: 0.5, green: 0.86, blue: 0.55, alpha: 1) }
        t.frame.origin = CGPoint(x: (side - t.frame.width) / 2, y: side + 18); u.frame.origin = CGPoint(x: (side - u.frame.width) / 2, y: t.frame.maxY + 4); addSubview(t); addSubview(u)
        setAccessibilityElement(true); setAccessibilityRole(.button); setAccessibilityLabel("\(name), \(state)")
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))
    }
    required init?(coder: NSCoder) { nil }
    private var rest: CGPoint { CGPoint(x: side / 2, y: side * 0.44) }
    private func slide(_ out: Bool) {
        let to = out ? CGPoint(x: side / 2, y: side * 0.06) : rest, was = disc.presentation()?.position ?? disc.position
        disc.position = to; spring(disc, "position", was, to, stiff: 120, damp: 15); disc.turn(out && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
    }
    private func tilt(_ p: CGPoint?) {
        var t = CATransform3DIdentity
        if let p, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion { t.m34 = -1 / (side * 4); t = CATransform3DRotate(t, (p.x / side - 0.5) * 0.3, 0, 1, 0); t = CATransform3DRotate(t, (0.5 - min(1, p.y / side)) * 0.3, 1, 0, 0); t = CATransform3DScale(t, 1.03, 1.03, 1) }
        spring(sleeve, "transform", NSValue(caTransform3D: sleeve.presentation()?.transform ?? sleeve.transform), NSValue(caTransform3D: t), stiff: 150, damp: 18); sleeve.transform = t
    }
    func hover(_ in: Bool) { guard on, `in` != inside else { return }; inside = `in`; slide(`in`); if !`in` { tilt(nil) } }
    override func hitTest(_ p: NSPoint) -> NSView? { on && frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseEntered(with e: NSEvent) { hover(true) }
    override func mouseExited(with e: NSEvent) { hover(false) }
    override func mouseMoved(with e: NSEvent) { if on { tilt(convert(e.locationInWindow, from: nil)) } }
    override func mouseDown(with e: NSEvent) {}
    override func mouseUp(with e: NSEvent) { if bounds.contains(convert(e.locationInWindow, from: nil)) { act() } }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
    override func accessibilityPerformPress() -> Bool { guard on else { return false }; act(); return true }
}
