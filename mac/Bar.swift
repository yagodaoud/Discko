import AppKit

// MARK: - Bar pieces

/// Icon-only button. Answers the first click even when another app has focus.
final class IconButton: NSButton {
    private var act: () -> Void = {}
    var lit = false { didSet { if lit != oldValue { shade() } } }
    var on = false { didSet { contentTintColor = on ? accent : base } }
    var accent = Bar.amber { didSet { if on { contentTintColor = accent } } }
    var base = NSColor.white { didSet { contentTintColor = on ? contentTintColor : base } }
    private var size: CGFloat = 16
    private(set) var symbol = ""

    private var label = ""
    /// The language changed.
    func retell() { setAccessibilityLabel(tr(label)) }
    convenience init(_ symbol: String, _ label: String, size: CGFloat = 16, act: @escaping () -> Void) {
        self.init(frame: .zero)
        self.act = act; self.size = size
        isBordered = false; imagePosition = .imageOnly; refusesFirstResponder = true; wantsLayer = true
        self.label = label; retell(); target = self; action = #selector(fire)
        contentTintColor = base; icon(symbol)
    }
    @objc private func fire() { act() }
    func icon(_ name: String) {
        guard name != symbol else { return }
        symbol = name
        image = NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: size, weight: .medium))
    }
    override func layout() { super.layout(); layer?.cornerRadius = bounds.height / 2 }
    private func shade() {
        let a = CABasicAnimation(keyPath: "backgroundColor"); a.fromValue = layer?.presentation()?.backgroundColor; a.duration = 0.18
        layer?.backgroundColor = lit ? rgba(255, 255, 255, 0.15) : rgba(255, 255, 255, 0); layer?.add(a, forKey: "bg")
    }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

final class Slider: NSView {
    var move: (CGFloat) -> Void = { _ in }, done: (CGFloat) -> Void = { _ in }
    private(set) var dragging = false
    private let rail = CALayer(), fillBar = CALayer()
    var value: CGFloat = 0 { didSet { if value != oldValue { place() } } }

    init(_ label: String) {
        super.init(frame: .zero)
        wantsLayer = true
        for l in [rail, fillBar] { l.actions = ["bounds": NSNull(), "position": NSNull(), "cornerRadius": NSNull()]; layer?.addSublayer(l) }
        rail.backgroundColor = rgba(255, 255, 255, 0.24); fillBar.backgroundColor = rgba(255, 255, 255)
        setAccessibilityElement(true); setAccessibilityRole(.slider); setAccessibilityLabel(tr(label))
    }
    required init?(coder: NSCoder) { nil }
    var lit = false { didSet { if lit != oldValue { place() } } }
    var enabled = true { didSet { if enabled != oldValue { if !enabled { dragging = false; lit = false }; place() } } }
    override func accessibilityValue() -> Any? { Int((value * 100).rounded()) }
    override func layout() { super.layout(); place() }
    private func place() {
        let h: CGFloat = (enabled && (lit || dragging)) ? 8 : 5, y = (bounds.height - h) / 2
        rail.frame = CGRect(x: 0, y: y, width: bounds.width, height: h); rail.cornerRadius = h / 2
        fillBar.frame = CGRect(x: 0, y: y, width: max(0, min(1, value)) * bounds.width, height: h); fillBar.cornerRadius = min(h, fillBar.frame.width) / 2
        fillBar.opacity = enabled ? 1 : 0.6
    }
    private func at(_ e: NSEvent) -> CGFloat { max(0, min(1, convert(e.locationInWindow, from: nil).x / max(1, bounds.width))) }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) { guard enabled else { return }; dragging = true; value = at(e); move(value) }
    override func mouseDragged(with e: NSEvent) { guard enabled else { return }; value = at(e); move(value) }
    override func mouseUp(with e: NSEvent) { guard enabled, dragging else { return }; dragging = false; value = at(e); done(value); place() }
}

/// Map of the displays: clicking one sends the window there.
struct Display { let id, name: String, frame: CGRect, current: Bool }

// MARK: - Control bar

final class Bar: NSView, NSPopoverDelegate {
    var send: (String) -> Void = { _ in }
    /// Dragging by the bar's background: how far the mouse moved; nil on release. Double-click returns it to the default spot.
    var drag: (CGPoint?) -> Void = { _ in }, home: () -> Void = {}, closed: () -> Void = {}
    private(set) var moving = false
    private var grip = CGPoint.zero
    override func hitTest(_ p: NSPoint) -> NSView? { let v = super.hitTest(p); return v is NSControl && !(v is NSTextField) || v is Slider ? v : v == nil ? nil : self }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) { if e.clickCount == 2 { home() }; grip = e.locationInWindow }
    override func mouseDragged(with e: NSEvent) {
        let p = e.locationInWindow, d = CGPoint(x: p.x - grip.x, y: grip.y - p.y)
        if !moving { guard hypot(d.x, d.y) > 4 else { return }; moving = true; popover?.close(); NSCursor.closedHand.set() }
        drag(d)
    }
    override func mouseUp(with e: NSEvent) { if moving { moving = false; drag(nil); NSCursor.arrow.set() } }
    func popoverWillClose(_ n: Notification) { closed() }
    private let glass = pane(28, tint: NSColor(srgbRed: 0.13, green: 0.11, blue: 0.1, alpha: 0.45))
    private(set) var shuffle, previous, play, next, again, like, words, scenes, devices, screens, full, desk, mute, pin, gear, find, queue, vibe: IconButton!
    let track = Slider("Posição da música"), volume = Slider("Volume")
    private let pos = NSTextField(labelWithString: "0:00"), dur = NSTextField(labelWithString: "0:00")
    private var buttons: [IconButton] { [shuffle, previous, play, next, again, like, words, scenes, devices, screens, full, desk, mute, pin, gear, find, queue, vibe] }
    /// Device the music is coming out of; nil when the source doesn't allow switching.
    /// The DJ is playing: its button shows up, and shuffle and repeat don't apply.
    var dj = false { didSet { guard dj != oldValue else { return }; updateLocks(); needsLayout = true } }
    /// Controls the current source really offers: whatever doesn't work disappears or goes inactive.
    var hasVolume = true { didSet { if hasVolume != oldValue { needsLayout = true } } }
    var hasShuffle = true { didSet { if hasShuffle != oldValue { updateLocks(); needsLayout = true } } }
    var hasRepeat = true { didSet { if hasRepeat != oldValue { updateLocks(); needsLayout = true } } }
    private func updateLocks() {
        shuffle.isEnabled = !dj && hasShuffle; shuffle.alphaValue = !dj && hasShuffle ? 1 : 0.35
        again.isEnabled = !dj && hasRepeat; again.alphaValue = !dj && hasRepeat ? 1 : 0.35
    }
    func retell() { buttons.forEach { $0.retell() }; track.setAccessibilityLabel(tr("Posição da música")); volume.setAccessibilityLabel(tr("Volume")) }
    var outlet: String? { didSet { if (outlet == nil) != (oldValue == nil) { needsLayout = true } } }
    private(set) var popover: NSPopover?
    static let amber = NSColor(srgbRed: 1, green: 0.71, blue: 0.42, alpha: 1)
    var accent = Bar.amber { didSet { if accent != oldValue { buttons.forEach { $0.accent = accent } } } }

    override var isFlipped: Bool { true }
    init() {
        super.init(frame: .zero)
        tip.opacity = 0
        appearance = NSAppearance(named: .darkAqua); wantsLayer = true
        layer?.shadowOpacity = 0.4; layer?.shadowRadius = 18; layer?.shadowOffset = CGSize(width: 0, height: -10)
        addSubview(glass)
        func make(_ s: String, _ l: String, _ cmd: String, _ size: CGFloat = 16) -> IconButton { IconButton(s, l, size: size) { [weak self] in self?.send(cmd); self?.showTip() } }
        shuffle = make("shuffle", "Aleatório", "shuffle", 14); previous = make("backward.fill", "Anterior", "previous"); play = make("play.fill", "Tocar ou pausar", "playpause", 25)
        next = make("forward.fill", "Próxima", "next"); again = make("repeat", "Repetir", "repeat", 14); like = make("heart", "Curtir", "like")
        words = make("quote.bubble", "Letra", "words"); scenes = make("paintpalette", "Temas", "scenes", 13); devices = make("hifispeaker", "Onde tocar", "devices"); screens = make("display", "Mover para outro monitor", "screens", 13); full = make("arrow.up.left.and.arrow.down.right", "Tela cheia", "toggleFull", 13); desk = make("menubar.dock.rectangle", "Papel de parede", "wall", 13)
        pin = make("pin", "Fixar o player", "pin", 13); gear = make("gearshape", "Ajustes", "settings", 16)
        find = make("magnifyingglass", "Buscar", "search"); queue = make("list.bullet", "Fila e playlists", "queue")
        vibe = make("sparkles", "DJ: mudar a vibe", "vibe"); vibe.isHidden = true
        mute = make("speaker.wave.2", "Mudo", "mute", 13)
        for b in [shuffle, again, like, words, pin, scenes, screens, full, desk] { b!.base = NSColor(white: 1, alpha: 0.62) }
        for t in [pos, dur] { t.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium); t.textColor = NSColor(white: 1, alpha: 0.8) }
        pos.alignment = .right
        (buttons as [NSView] + [track, volume, pos, dur]).forEach(addSubview)
    }
    required init?(coder: NSCoder) { nil }

    override func layout() {
        super.layout()
        let w = bounds.width, small = w < 460, pad: CGFloat = small ? 12 : 18, gap: CGFloat = small ? 12 : 20
        glass.frame = bounds
        layer?.shadowPath = CGPath(roundedRect: bounds, cornerWidth: 28, cornerHeight: 28, transform: nil)
        // wide: track and room on the left, music in the middle, panels and volume on the right
        let wide = w >= 640, side: CGFloat = wide ? 160 : 0
        let left = wide ? w - 2 * pad - 2 * (side + 24) : (w - 2 * pad - gap) * (small ? 0.6 : 0.63), lx = wide ? pad + side + 24 : pad, right = wide ? side : w - 2 * pad - gap - left, rx = w - pad - right
        let mid: [IconButton] = small ? [previous, play, next] : [hasShuffle ? shuffle : nil, previous, play, next, hasRepeat ? again : nil].compactMap { $0 }
        for b in buttons where b !== like { b.isHidden = false }; vibe.isHidden = !dj
        shuffle.isHidden = small || !hasShuffle; again.isHidden = small || !hasRepeat; words.isHidden = small; gear.isHidden = small; find.isHidden = !wide; screens.isHidden = !wide; desk.isHidden = !wide; pos.isHidden = small; dur.isHidden = small; devices.isHidden = !wide || outlet == nil
        mute.isHidden = !hasVolume; volume.isHidden = !hasVolume
        var x = lx + (left - CGFloat(mid.count) * 38 - 8 - CGFloat(mid.count - 1) * 6) / 2
        for b in mid { let s: CGFloat = b === play ? 46 : 38; b.frame = CGRect(x: x, y: 32 - s / 2, width: s, height: s); x += s + 6 }
        let tx: CGFloat = small ? 0 : 44
        pos.frame = CGRect(x: lx - 4, y: 60, width: 38, height: 16); dur.frame = CGRect(x: lx + left - 34, y: 60, width: 42, height: 16)
        track.frame = CGRect(x: lx + tx, y: 55, width: left - 2 * tx, height: 26)
        func ends(_ l: [IconButton], _ s: CGFloat, _ y: CGFloat, _ gap: CGFloat) { var x = w - pad; for b in l.reversed() where !b.isHidden { x -= s; b.frame = CGRect(x: x, y: y - s / 2, width: s, height: s); x -= gap } }
        if wide {
            x = pad; for b in [like!, words!, devices!, vibe!] where !b.isHidden { b.frame = CGRect(x: x, y: 13, width: 38, height: 38); x += 44 }
            x = pad + 5; for b in [scenes!, screens!, full!, desk!, pin!] { b.frame = CGRect(x: x, y: 54, width: 28, height: 28); x += 32 }
            ends([find, queue, gear], 38, 32, 6); mute.frame = CGRect(x: rx + 2, y: 54, width: 28, height: 28); volume.frame = CGRect(x: rx + 36, y: 55, width: side - 42, height: 26)
        } else {
            let l = [vibe!, like!, words!, queue!, scenes!, gear!, full!].filter { !$0.isHidden }; ends(l, min(38, right / CGFloat(max(1, l.count))), 32, 0)
            mute.frame = CGRect(x: rx, y: 54, width: 28, height: 28); volume.frame = CGRect(x: rx + 32, y: 55, width: right - 66, height: 26); pin.frame = CGRect(x: w - pad - 28, y: 54, width: 28, height: 28)
        }
    }

    func hover(_ p: CGPoint?) {
        for b in buttons { b.lit = p.map { !b.isHidden && b.isEnabled && b.frame.contains($0) } ?? false }
        let over = p == nil || moving ? nil : buttons.first(where: \.lit)
        if over !== tipped { tipped = over; tipWait?.invalidate(); tipWait = nil
            if over == nil || tip.opacity > 0 { showTip() } // one is already open: the next comes right away
            else { tipWait = Timer.scheduledTimer(withTimeInterval: 0.35, repeats: false) { [weak self] _ in self?.showTip() } }
        }
        for s in [track, volume] { s.lit = p.map { !s.isHidden && s.enabled && s.frame.contains($0) } ?? false }
    }
    // Our own tooltip: the macOS one is slow and doesn't show when another app has focus.
    private let tip = Still()
    private var tipped: IconButton?, tipWait: Timer?
    private func hint(_ b: IconButton) -> String {
        switch b {
        case shuffle: return tr(b.on ? "Aleatório ligado" : "Aleatório")
        case again: return tr(!b.on ? "Repetir" : b.symbol == "repeat.1" ? "Repetindo esta música" : "Repetindo a lista")
        case play: return tr(b.symbol == "pause.fill" ? "Pausar" : "Tocar")
        case words: return tr(b.on ? "Esconder a letra" : "Letra na parede")
        case devices: return outlet.flatMap { $0.isEmpty ? nil : tr("Tocando em %@", $0) } ?? tr("Onde tocar")
        case pin: return tr(b.on ? "Soltar o player" : "Fixar o player")
        case like: return tr(b.on ? "Tirar dos curtidos" : "Curtir")
        case full: return b.symbol.contains("down.right.and") ? tr("Sair da tela cheia") : tr("Tela cheia")
        case desk: return tr("Papel de parede: atrás dos ícones e do Dock")
        case mute: return b.symbol == "speaker.slash" ? tr("Ligar o som") : tr("Mudo")
        default: return b.accessibilityLabel() ?? ""
        }
    }
    private func showTip() {
        var to: Float = 0
        if let b = tipped, b.lit, popover?.isShown != true, let scale = window?.backingScaleFactor {
            let (pic, size) = chip(hint(b), 12, 26, scale); to = 1
            if tip.superlayer == nil { layer?.addSublayer(tip) }
            let above = frame.minY > 40
            tip.contents = pic
            tip.frame = CGRect(x: (b.frame.midX - size.width / 2).rounded(), y: above ? -size.height - 8 : bounds.height + 8, width: size.width, height: size.height)
        }
        guard tip.opacity != to else { return }
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = tip.presentation()?.opacity ?? tip.opacity; a.duration = 0.15
        tip.opacity = to; tip.add(a, forKey: "o")
    }
    func time(_ now: Double, _ total: Double) {
        func clock(_ ms: Double) -> String { let x = Int(ms / 1000); return "\(x / 60):" + String(format: "%02d", x % 60) }
        let a = clock(now), b = clock(total)
        if pos.stringValue != a { pos.stringValue = a }
        if dur.stringValue != b { dur.stringValue = b }
        if !track.dragging { track.value = total > 0 ? CGFloat(now / total) : 0 }
    }
    func show(volume v: Int) {
        if !volume.dragging { volume.value = CGFloat(v) / 100 }
        mute.icon(v == 0 ? "speaker.slash" : v < 50 ? "speaker.wave.1" : "speaker.wave.2")
    }

    func pickScene(_ now: String, album: Palette?, _ pick: @escaping (String) -> Void) {
        if let p = popover, p.isShown { p.close(); return }
        let cols = 4, w: CGFloat = 92, h: CGFloat = 78, rows = (Theme.shown.count + cols - 1) / cols
        let v = NSView(frame: CGRect(x: 0, y: 0, width: CGFloat(cols) * w + 20, height: CGFloat(rows) * h + 20)), p = NSPopover(), c = NSViewController()
        for (i, t) in Theme.shown.enumerated() {
            let b = ThemeButton(frame: CGRect(x: 10 + CGFloat(i % cols) * w, y: v.frame.height - 10 - CGFloat(i / cols + 1) * h, width: w, height: h))
            let pair = t.id == "capa" && album != nil ? [album!.light.cgColor, album!.room.cgColor] : t.swatch.map { hex($0) }
            b.set(t, pair, on: t.id == now) { [weak p] in p?.close(); pick(t.id) }
            v.addSubview(b)
        }
        c.view = v; p.contentViewController = c; p.behavior = .transient; p.appearance = NSAppearance(named: .darkAqua)
        p.delegate = self; p.show(relativeTo: scenes.bounds, of: scenes, preferredEdge: .minY); popover = p
    }
    func pickDevice(_ all: [Outlet], _ pick: @escaping (String) -> Void) {
        let w: CGFloat = 270, h: CGFloat = 38, v = NSView(frame: CGRect(x: 0, y: 0, width: w, height: CGFloat(max(1, all.count)) * h + 16)), p = NSPopover(), c = NSViewController()
        for (i, d) in all.enumerated() {
            let b = OutletButton(frame: CGRect(x: 8, y: v.frame.height - 8 - CGFloat(i + 1) * h, width: w - 16, height: h))
            b.set(d) { [weak p] in p?.close(); if !d.active { pick(d.id) } }
            v.addSubview(b)
        }
        if all.isEmpty { let l = NSTextField(labelWithString: tr("Nenhum aparelho por perto")); l.textColor = .secondaryLabelColor; l.alignment = .center; l.frame = CGRect(x: 0, y: 18, width: w, height: 18); v.addSubview(l) }
        c.view = v; p.contentViewController = c; p.behavior = .transient; p.appearance = NSAppearance(named: .darkAqua)
        p.delegate = self; p.show(relativeTo: devices.bounds, of: devices, preferredEdge: .minY); popover = p
    }
    func pickScreen(_ all: [Display], _ pick: @escaping (String) -> Void) {
        if let p = popover, p.isShown { p.close(); return }
        guard let box = all.map(\.frame).reduce(nil, { (a: CGRect?, b) in a?.union(b) ?? b }) else { return }
        let k = min(270 / box.width, 190 / box.height), size = CGSize(width: box.width * k + 28, height: box.height * k + 28)
        let v = NSView(frame: CGRect(origin: .zero, size: size)), p = NSPopover(), c = NSViewController()
        for d in all {
            let b = MapButton(frame: CGRect(x: 14 + (d.frame.minX - box.minX) * k + 1, y: 14 + (d.frame.minY - box.minY) * k + 1, width: d.frame.width * k - 3, height: d.frame.height * k - 3))
            b.set(d) { [weak p] in p?.close(); if !d.current { pick(d.id) } }
            v.addSubview(b)
        }
        c.view = v; p.contentViewController = c; p.behavior = .transient; p.appearance = NSAppearance(named: .darkAqua)
        p.delegate = self; p.show(relativeTo: screens.bounds, of: screens, preferredEdge: .minY); popover = p
    }
}

/// Color swatch with the theme's name.
final class ThemeButton: NSButton {
    private var act: () -> Void = {}
    private let dot = CAGradientLayer(), halo = CALayer()
    func set(_ t: Theme, _ pair: [CGColor], on: Bool, _ act: @escaping () -> Void) {
        self.act = act; target = self; action = #selector(fire); isBordered = false; title = ""; wantsLayer = true; focusRingType = .none
        setAccessibilityLabel(t.name); toolTip = t.id == "auto" ? tr("Manhã de dia, hora dourada às 16h, noite às 18h") : t.id == "capa" ? tr("A sala pega as cores do disco que está tocando") : nil
        halo.frame = CGRect(x: bounds.midX - 23, y: 5, width: 46, height: 46); halo.cornerRadius = 23; halo.borderWidth = 2; halo.borderColor = rgba(255, 255, 255, on ? 0.95 : 0)
        dot.frame = CGRect(x: bounds.midX - 18, y: 10, width: 36, height: 36); dot.cornerRadius = 18; dot.colors = pair; dot.startPoint = .zero; dot.endPoint = CGPoint(x: 1, y: 1)
        if t.id == "auto" { dot.locations = [0.5, 0.5] }
        if let p = t.pack, let i = Craft.badge(p) { dot.contents = i; dot.contentsGravity = .resizeAspectFill; dot.masksToBounds = true; dot.colors = nil }
        dot.borderWidth = 0.5; dot.borderColor = rgba(255, 255, 255, 0.3)
        let name = NSTextField(labelWithString: t.name); name.font = .systemFont(ofSize: 11, weight: on ? .semibold : .regular); name.textColor = NSColor(white: 1, alpha: on ? 1 : 0.75); name.alignment = .center; name.lineBreakMode = .byTruncatingTail
        // a long name shrinks a little instead of getting an ellipsis; measured as if selected, so the size doesn't change
        var pt: CGFloat = 11
        while pt > 9 { name.font = .systemFont(ofSize: pt, weight: .semibold); if ceil(name.intrinsicContentSize.width) <= bounds.width - 2 { break }; pt -= 0.25 }
        name.font = .systemFont(ofSize: pt, weight: on ? .semibold : .regular)
        name.frame = CGRect(x: -4, y: 56, width: bounds.width + 8, height: 16) // the slack comes from the text field itself
        layer?.addSublayer(halo); layer?.addSublayer(dot); addSubview(name)
    }
    override var isFlipped: Bool { true }
    override func hitTest(_ p: NSPoint) -> NSView? { frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    @objc private func fire() { act() }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
}

private final class OutletButton: NSButton {
    private var act: () -> Void = {}
    func set(_ d: Outlet, _ act: @escaping () -> Void) {
        self.act = act; target = self; action = #selector(fire); isBordered = false; title = ""; wantsLayer = true; focusRingType = .none; layer?.cornerRadius = 8
        setAccessibilityLabel(d.name)
        if d.active { layer?.backgroundColor = rgba(255, 236, 210, 0.16) }
        let kinds = ["computer": "desktopcomputer", "smartphone": "iphone", "tablet": "ipad", "tv": "tv", "automobile": "car", "audiodongle": "hifispeaker", "castvideo": "tv"]
        let pic = NSImageView(image: NSImage(systemSymbolName: kinds[d.kind.lowercased()] ?? "hifispeaker", accessibilityDescription: nil) ?? NSImage()), name = NSTextField(labelWithString: d.name)
        pic.contentTintColor = d.active ? Bar.amber : NSColor(white: 1, alpha: 0.7); pic.frame = CGRect(x: 10, y: 9, width: 20, height: 20)
        name.font = .systemFont(ofSize: 13, weight: d.active ? .semibold : .regular); name.textColor = NSColor(white: 1, alpha: d.active ? 1 : 0.85); name.lineBreakMode = .byTruncatingTail; name.frame = CGRect(x: 40, y: 10, width: bounds.width - 50, height: 18)
        addSubview(pic); addSubview(name)
    }
    override var isFlipped: Bool { true }
    override func hitTest(_ p: NSPoint) -> NSView? { frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    @objc private func fire() { act() }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
}

private final class MapButton: NSButton {
    private var act: () -> Void = {}
    func set(_ d: Display, _ act: @escaping () -> Void) {
        self.act = act; target = self; action = #selector(fire); isBordered = false; wantsLayer = true; toolTip = d.name
        layer?.cornerRadius = 7; layer?.borderWidth = 1; layer?.borderColor = rgba(255, 255, 255, 0.3)
        layer?.backgroundColor = d.current ? hex(0xf3ede4) : rgba(255, 255, 255, 0.16)
        cell?.wraps = true
        attributedTitle = NSAttributedString(string: d.name, attributes: [.font: NSFont.systemFont(ofSize: 11, weight: .medium), .foregroundColor: d.current ? NSColor.black : NSColor.white,
                                                                          .paragraphStyle: { let p = NSMutableParagraphStyle(); p.alignment = .center; return p }()])
    }
    @objc private func fire() { act() }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
}
