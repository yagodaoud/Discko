import AppKit
import ServiceManagement

// MARK: - Settings: a glass panel inside the room

/// Every change applies right away, with the room showing beside it.
final class Panel: NSView {
    static let waits = [0, 1, 2, 5, 10, 15, 20, 30, 60]
    static let sources = [("Automático", "auto"), ("Spotifast", "spotifast"), ("Spotify", "spotify"), ("Apple Music", "music"), ("YouTube Music", "youtube")]
    private weak var app: App?
    private let back = pane(28, tint: NSColor(srgbRed: 0.09, green: 0.075, blue: 0.065, alpha: 0.55)), scroll = NSScrollView(), page = Page()
    private let close: () -> Void
    private final class Page: NSView { override var isFlipped: Bool { true } }
    override var isFlipped: Bool { true }

    init(_ a: App, height: CGFloat, close: @escaping () -> Void) {
        app = a; self.close = close
        super.init(frame: CGRect(x: 0, y: 0, width: 348, height: height)); wantsLayer = true; appearance = NSAppearance(named: .darkAqua)
        addSubview(back); scroll.documentView = page; scroll.drawsBackground = false; scroll.hasVerticalScroller = false; scroll.automaticallyAdjustsContentInsets = false; scroll.wantsLayer = true; scroll.layer?.cornerRadius = 28; scroll.layer?.masksToBounds = true
        addSubview(scroll); fill()
    }
    required init?(coder: NSCoder) { nil }
    override func layout() { super.layout(); back.frame = bounds; scroll.frame = bounds }
    override func hitTest(_ p: NSPoint) -> NSView? { super.hitTest(p) }
    override func mouseDown(with e: NSEvent) {}

    func fill() {
        guard let app else { return }
        let p = app.prefs, taste = Taste(p), w: CGFloat = 348, m: CGFloat = 16, at = scroll.contentView.bounds.origin
        page.subviews.forEach { $0.removeFromSuperview() }
        var y: CGFloat = 20, card = Page(), cy: CGFloat = 0; let cw = w - 2 * m
        let t = words(tr("Ajustes"), 22, .bold); t.frame.origin = CGPoint(x: m + 4, y: y); page.addSubview(t)
        let x = IconButton("xmark", "Fechar", size: 12) { [weak self] in self?.close() }; x.frame = CGRect(x: w - m - 30, y: y, width: 30, height: 30); x.lit = true; page.addSubview(x); y += 44
        func open(_ name: String) {
            let l = words(tr(name).uppercased(), 11, .bold, 0.5); l.frame.origin = CGPoint(x: m + 6, y: y); page.addSubview(l); y = l.frame.maxY + 7
            card = Page(frame: CGRect(x: m, y: y, width: cw, height: 0)); card.wantsLayer = true; card.layer?.backgroundColor = rgba(255, 255, 255, 0.07); card.layer?.cornerRadius = 18; page.addSubview(card); cy = 6
        }
        func shut() { cy += 6; card.frame.size.height = cy; y = card.frame.maxY + 18 }
        func line(_ name: String, _ sub: String? = nil, _ v: NSView? = nil) {
            let l = words(tr(name), 13, .medium, 0.95), h: CGFloat = sub == nil ? 40 : 54; l.frame.origin = CGPoint(x: 14, y: cy + (sub == nil ? 12 : 9)); card.addSubview(l)
            if let sub = sub.map({ tr($0) }) { let s = words(sub, 11, .regular, 0.55); s.frame = CGRect(x: 14, y: cy + 28, width: cw - 28 - (v?.frame.width ?? 0) - 8, height: 15); s.lineBreakMode = .byTruncatingTail; s.toolTip = sub; card.addSubview(s) }
            if let v { v.frame.origin = CGPoint(x: cw - 14 - v.frame.width, y: cy + (h - v.frame.height) / 2); card.addSubview(v) }; cy += h
        }
        func slide(_ name: String, _ f: CGFloat, _ say: @escaping (CGFloat) -> String, live: Bool = true, _ act: @escaping (CGFloat) -> Void) {
            let l = words(tr(name), 13, .medium, 0.95), v = words(say(f), 12, .medium, 0.6), s = Slider(name); l.frame.origin = CGPoint(x: 14, y: cy + 9); card.addSubview(l)
            v.alignment = .right; v.frame = CGRect(x: cw - 134, y: cy + 10, width: 120, height: 16); card.addSubview(v); s.frame = CGRect(x: 14, y: cy + 30, width: cw - 28, height: 24); s.value = f; card.addSubview(s)
            s.move = { v.stringValue = say($0); if live { act($0) } }; s.done = { v.stringValue = say($0); act($0) }; cy += 60
        }
        func flip(_ name: String, _ sub: String? = nil, _ on: Bool, _ act: @escaping (Bool) -> Void) { line(name, sub, Toggle(name, on, act)) }
        func percent(_ low: CGFloat, _ f: CGFloat) -> Int { Int((low + f * (100 - low)).rounded()) }

        open("Música")
        var bx: CGFloat = 6; let bw = (cw - 12) / CGFloat(Self.sources.count)
        for (name, id) in Self.sources {
            let s: Source? = id == "spotifast" ? app.player.fast : id == "spotify" ? app.player.official : id == "music" ? app.player.apple : id == "youtube" ? app.player.yt : nil
            let pic = s == nil ? NSImage(systemSymbolName: "sparkles", accessibilityDescription: nil)
                : s?.installed.map { NSWorkspace.shared.icon(forFile: $0.path) } ?? (id == "youtube" ? YouTubeMusic.logo : nil)
            let b = AppButton(frame: CGRect(x: bx, y: cy + 4, width: bw, height: 84)); b.set(tr(name), pic, on: app.player.choice == id) { [weak self] in app.setPlayer(id); self?.fill() }
            b.isEnabled = s == nil || s is YouTubeMusic || s?.installed != nil; b.alphaValue = b.isEnabled ? 1 : 0.35; card.addSubview(b); bx += bw
        }
        cy += 92
        let on = app.account.on; line("Conta do Spotify", on ? "Conectada: fila e busca" : "Pra ver a fila e buscar", GlassButton(on ? Tongue.english ? "Log out" : "Sair" : "Conectar", size: 12) { on ? app.logOut() : app.openConnect() }); shut()

        open("Sala")
        let tw = (cw - 12) / 4
        for (i, t) in Theme.shown.enumerated() {
            let b = ThemeButton(frame: CGRect(x: 6 + CGFloat(i % 4) * tw, y: cy + CGFloat(i / 4) * 76, width: tw, height: 76)), a = app.view.palette, pair = t.id == "capa" && a != nil ? [a!.light.cgColor, a!.room.cgColor] : t.swatch.map { hex($0) }
            b.set(t, pair, on: t.id == app.scene) { [weak self] in p.set(t.id, forKey: "scene"); app.configure(); self?.fill() }; card.addSubview(b)
            if let p = t.pack { b.menu = Choices([(p.stock ? "Editar uma cópia" : "Editar tema", { app.editTheme(t.id) })] + (p.stock ? [] : [("Mover para o Lixo", { app.removeTheme(t.id) })])) }
        }
        cy += CGFloat((Theme.shown.count + 3) / 4) * 76 + 4
        let make = GlassButton("Criar tema", icon: "paintbrush", size: 12) { app.newTheme() }, get = GlassButton("Abrir tema", size: 12) { app.openTheme() }
        make.frame.origin = CGPoint(x: 14, y: cy + 2); get.frame.origin = CGPoint(x: make.frame.maxX + 8, y: cy + 2); card.addSubview(make); card.addSubview(get); cy += 44
        for (n, why) in Craft.broken.prefix(3) { let l = words("\(n): \(why)", 11, .regular, 0.6, wrap: cw - 28); l.frame.origin = CGPoint(x: 14, y: cy); card.addSubview(l); cy += l.frame.height + 8 }
        slide("Força da cor", CGFloat(taste.tint - 15) / 85, { "\(percent(15, $0))%" }, live: false) { p.set(percent(15, $0), forKey: "forcaCor"); app.configure() }
        flip("Nome na capa", "Música, artista e álbum", taste.title) { p.set(!$0, forKey: "semTitulo"); app.configure() }
        flip("Por cima da barra do Mac", "Em tela cheia, a sala vai até o topo", !p.bool(forKey: "barraDoMac")) { p.set(!$0, forKey: "barraDoMac"); app.configure() }
        line("Papel de parede", "Atrás dos ícones e do Dock", GlassButton("Ativar", size: 12) { app.enterWall() })
        flip("Papel de parede só com música", "Na pausa, volta o seu de sempre", p.bool(forKey: "soTocando")) { p.set($0, forKey: "soTocando") }
        flip("Player sempre visível", nil, p.bool(forKey: "fixo")) { app.view.pin($0) }; shut()

        open("Detalhes da sala"); let d = taste.decor
        let reset = GlassButton("Voltar ao padrão", size: 12) { [weak self] in Decor.keys.forEach { p.removeObject(forKey: $0) }; app.configure(); self?.fill() }; reset.on = d != Decor()
        func keep(_ v: Any, _ key: String) { p.set(v, forKey: key); app.configure(); reset.on = Decor(p) != Decor() }
        /// From -100 to 100, and the middle holds the control: that's the photo as it is.
        func both(_ f: CGFloat) -> Int { let n = Int((f * 200).rounded()) - 100; return abs(n) < 7 ? 0 : n }
        func say(_ f: CGFloat, _ less: String, _ more: String) -> String { let n = both(f); return n == 0 ? tr("Da foto") : "\(tr(n < 0 ? less : more)) \(abs(n))%" }
        slide("Luz do abajur", CGFloat(d.bright + 100) / 200, { say($0, "Mais fraca", "Mais forte") }) { keep(both($0), "luzAbajur") }
        slide("Tom do abajur", CGFloat(d.warm + 100) / 200, { say($0, "Mais frio", "Mais quente") }) { keep(both($0), "tomAbajur") }
        func paints(_ name: String, _ all: [Finish], _ now: String, _ key: String) {
            let row = Page(frame: CGRect(x: 0, y: 0, width: CGFloat(all.count) * 34, height: 34))
            for (i, f) in all.enumerated() { row.addSubview(PaintButton(frame: CGRect(x: CGFloat(i) * 34, y: 0, width: 34, height: 34), f, on: f.id == now) { [weak self] in keep(f.id, key); self?.fill() }) }
            line(name, all.first { $0.id == now }?.title ?? all[0].title, row)
        }
        if Theme.of(app.scene).pack == nil { // only the app's photos have the mask of each piece
            paints("Toca-discos", Finish.decks, d.deck, "toca"); paints("Madeira", Finish.woods, d.wood, "madeira")
        }
        let sky = words(tr("Clima"), 13, .medium, 0.95); sky.frame.origin = CGPoint(x: 14, y: cy + 10); card.addSubview(sky); cy += 32
        let airs = [("Do tema", "auto", "sparkles"), ("Nada", "nada", "circle.slash"), ("Chuva", "chuva", "cloud.rain"), ("Neve", "neve", "snowflake"), ("Poeira", "poeira", "sun.max")], aw = (cw - 20) / CGFloat(airs.count)
        for (i, (name, id, icon)) in airs.enumerated() {
            let b = AppButton(frame: CGRect(x: 10 + CGFloat(i) * aw, y: cy, width: aw, height: 74)); b.set(tr(name), NSImage(systemSymbolName: icon, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 19, weight: .regular)), on: d.air == id, small: true) { [weak self] in keep(id, "clima"); self?.fill() }
            card.addSubview(b)
        }
        cy += 80; line("Em todos os temas", nil, reset); shut()

        open("Letra e som")
        flip("Letra na parede", "Clique num verso pra pular até ele", p.bool(forKey: "letra")) { p.set($0, forKey: "letra"); app.configure() }
        flip("Chiado de vinil", nil, p.bool(forKey: "crackle")) { p.set($0, forKey: "crackle"); app.configure() }
        slide("Volume do chiado", CGFloat(taste.crackle - 5) / 95, { "\(percent(5, $0))%" }) { p.set(percent(5, $0), forKey: "chiadoVolume"); app.configure() }; shut()

        open("Descanso"); let last = CGFloat(Self.waits.count - 1)
        func wait(_ f: CGFloat) -> Int { Self.waits[Int((f * last).rounded())] }
        flip("Manter a tela acesa", "Em tela cheia, tocando e na tomada", !p.bool(forKey: "deixaApagar")) { p.set(!$0, forKey: "deixaApagar"); app.configure() }
        slide("Relógio com a música parada", CGFloat(Self.waits.firstIndex(of: app.restMinutes) ?? 4) / last, { let n = wait($0); return n == 0 ? tr("Nunca") : n == 60 ? tr("1 hora") : "\(n) min" }) { p.set(wait($0), forKey: "descanso"); app.configure() }
        slide("Escurecer a sala", CGFloat(taste.dark - 40) / 60, { "\(percent(40, $0))%" }) { p.set(percent(40, $0), forKey: "escuro"); app.configure(); app.view.peekRest() }; shut()

        open("Idioma")
        let tongues = [("Automático", "auto"), ("Português", "pt"), ("English", "en")].map { name, id in
            GlassButton(name, main: Tongue.choice == id, size: 11.5) { [weak self] in app.setLanguage(id); self?.fill() }
        }
        let gap: CGFloat = 6; var lx = ((card.bounds.width - tongues.reduce(-gap) { $0 + $1.frame.width + gap }) / 2).rounded()
        for b in tongues { b.frame.origin = CGPoint(x: lx, y: cy + 6); card.addSubview(b); lx += b.frame.width + gap }
        cy += 45; shut()

        open("Mac")
        flip("Abrir ao iniciar o Mac", nil, SMAppService.mainApp.status == .enabled) { _ in app.toggleLogin() }
        line("Abertura", nil, GlassButton("Ver de novo", size: 12) { app.replay() }); shut()
        page.frame = CGRect(x: 0, y: 0, width: w, height: y + 4); scroll.contentView.scroll(to: at); scroll.reflectScrolledClipView(scroll.contentView)
    }
}

private final class AppButton: NSButton {
    private var act: () -> Void = {}
    func set(_ t: String, _ icon: NSImage?, on: Bool, small: Bool = false, _ act: @escaping () -> Void) {
        self.act = act; target = self; action = #selector(fire); isBordered = false; title = ""; wantsLayer = true; focusRingType = .none; setAccessibilityLabel(t)
        layer?.cornerRadius = 13; layer?.backgroundColor = rgba(255, 236, 210, on ? 0.2 : 0)
        let pic = NSImageView(image: icon ?? NSImage()), n = words(t, 10.5, on ? .semibold : .medium, on ? 1 : 0.7); pic.contentTintColor = Bar.amber; pic.imageScaling = small ? .scaleNone : .scaleProportionallyUpOrDown
        pic.frame = CGRect(x: bounds.midX - 18, y: 8, width: 36, height: 36); n.alignment = .center; // a long name drops to a second line
        // measures as if selected: choosing must not break the line or change the height
        let full = words(t, 10.5, .semibold).frame.width, room = bounds.width - (small ? 2 : 6)
        if small || !t.contains(" "), full > room { n.font = .systemFont(ofSize: 10.5 * room / full, weight: on ? .semibold : .medium) }
        let two = !small && full > room && t.contains(" "); if two { n.maximumNumberOfLines = 2; n.stringValue = t.replacingOccurrences(of: " ", with: "\n") }
        n.frame = CGRect(x: 0, y: 51, width: bounds.width, height: two ? 28 : 14); addSubview(pic); addSubview(n)
    }
    override var isFlipped: Bool { true }
    override func hitTest(_ p: NSPoint) -> NSView? { isEnabled && frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    @objc private func fire() { act() }
}

/// Finish dot: the color of the turntable or of the wood.
private final class PaintButton: NSButton {
    private var act: () -> Void = {}
    init(frame: NSRect, _ f: Finish, on: Bool, _ act: @escaping () -> Void) {
        super.init(frame: frame); self.act = act; target = self; action = #selector(fire); isBordered = false; title = ""; wantsLayer = true; focusRingType = .none; setAccessibilityLabel(tr(f.title)); toolTip = tr(f.title)
        let halo = CALayer(), dot = CALayer(); halo.frame = bounds.insetBy(dx: 2, dy: 2); halo.cornerRadius = 15; halo.borderWidth = 2; halo.borderColor = rgba(255, 255, 255, on ? 0.95 : 0)
        dot.frame = bounds.insetBy(dx: 6, dy: 6); dot.cornerRadius = 11; dot.backgroundColor = hex(f.swatch); dot.borderWidth = 0.5; dot.borderColor = rgba(255, 255, 255, 0.35); layer?.addSublayer(halo); layer?.addSublayer(dot)
    }
    required init?(coder: NSCoder) { nil }
    override var isFlipped: Bool { true }
    override func hitTest(_ p: NSPoint) -> NSView? { frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    @objc private func fire() { act() }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
}

/// Right-click menu.
final class Choices: NSMenu {
    private var acts: [() -> Void] = []
    convenience init(_ l: [(String, () -> Void)]) { self.init(title: ""); acts = l.map(\.1); for (i, x) in l.enumerated() { let m = addItem(withTitle: tr(x.0), action: #selector(go(_:)), keyEquivalent: ""); m.target = self; m.tag = i } }
    @objc private func go(_ m: NSMenuItem) { acts[m.tag]() }
}
