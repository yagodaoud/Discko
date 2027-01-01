import AppKit

/// Layer with no implicit animation: only what the scene orders moves.
final class Still: CALayer { override func action(forKey event: String) -> CAAction? { nil } }

/// Downloads the covers and keeps only the compressed file (~100 KB each); the open image lives just long enough to be baked.
final class Covers {
    private var files: [String: Data] = [:], order: [String] = []
    private let net: URLSession = { let c = URLSessionConfiguration.ephemeral; c.urlCache = nil; c.timeoutIntervalForRequest = 15; return URLSession(configuration: c) }()

    func get(_ url: String, max: Int, _ done: @escaping (CGImage?) -> Void) {
        func open(_ d: Data) -> CGImage? { CGImageSourceCreateWithData(d as CFData, [kCGImageSourceShouldCache: false] as CFDictionary).flatMap { decode($0, max: max) }.map(middle) }
        /// Rectangular cover (YouTube videos): keep the middle instead of stretching.
        func middle(_ i: CGImage) -> CGImage {
            let n = min(i.width, i.height); guard n * 100 < Swift.max(i.width, i.height) * 95 else { return i }
            return i.cropping(to: CGRect(x: (i.width - n) / 2, y: (i.height - n) / 2, width: n, height: n)) ?? i
        }
        if let d = files[url] { return done(open(d)) }
        if url.hasPrefix("amostra:") { return done(Craft.sample(url)) }
        if url.hasPrefix("file://"), let u = URL(string: url), u.path.contains("/Discko/capas/") { return done((try? Data(contentsOf: u)).flatMap(open)) }
        guard let u = URL(string: url), u.scheme == "https" else { return done(nil) }
        net.dataTask(with: u) { [weak self] d, r, _ in
            let good = (r as? HTTPURLResponse)?.statusCode == 200 ? d : nil
            DispatchQueue.main.async {
                guard let self, let good, let img = open(good) else { return done(nil) }
                if self.files.updateValue(good, forKey: url) == nil { self.order.append(url) }
                if self.order.count > 120 { self.files[self.order.removeFirst()] = nil }
                done(img)
            }
        }.resume()
    }

    // Small covers for the lists: opened outside the animation and kept ready for scrolling (~6 MB at most).
    private let ready: NSCache<NSString, CGImage> = { let c = NSCache<NSString, CGImage>(); c.totalCostLimit = 6 << 20; return c }(), work = DispatchQueue(label: "capinhas", qos: .userInitiated)
    private var waiting: [String: [(CGImage?, Bool) -> Void]] = [:]
    /// The second value says whether the cover arrived later (then it fades in).
    func thumb(_ url: String, max: Int, _ done: @escaping (CGImage?, Bool) -> Void) {
        let k = "\(max)|\(url)"
        if let i = ready.object(forKey: k as NSString) { return done(i, false) }
        if waiting[k] != nil { waiting[k]?.append(done); return } // the same cover in several rows: a single request
        waiting[k] = [done]
        func finish(_ i: CGImage?) { if let i { ready.setObject(i, forKey: k as NSString, cost: i.bytesPerRow * i.height) }; waiting.removeValue(forKey: k)?.forEach { $0(i, true) } }
        func open(_ read: @escaping () -> Data?) {
            work.async {
                let i = autoreleasepool { read().flatMap { CGImageSourceCreateWithData($0 as CFData, [kCGImageSourceShouldCache: false] as CFDictionary) }.flatMap { decode($0, max: max) } }
                DispatchQueue.main.async { finish(i) }
            }
        }
        if let d = files[url] { return open { d } }
        guard let u = URL(string: url) else { return finish(nil) }
        if u.isFileURL, u.path.contains("/Discko/capas/") { return open { try? Data(contentsOf: u) } }
        guard u.scheme == "https" else { return finish(nil) }
        net.dataTask(with: u) { [weak self] d, r, _ in
            let good = (r as? HTTPURLResponse)?.statusCode == 200 ? d : nil
            DispatchQueue.main.async {
                guard let self else { return }
                if let good, self.files.updateValue(good, forKey: url) == nil { self.order.append(url); if self.order.count > 120 { self.files[self.order.removeFirst()] = nil } }
                open { good }
            }
        }.resume()
    }
}
/// Changes the image; one that arrived later appears gradually.
func reveal(_ l: CALayer, _ i: CGImage?, _ late: Bool) {
    guard let i else { return }
    if late { let f = CATransition(); f.type = .fade; f.duration = 0.25; l.add(f, forKey: "capa") }
    l.contents = i
}

/// Glass tab at the edge, showing what's in the drawer: search and lists.
final class Edge: NSView, Tappable {
    var shown = false
    var tappable: Bool { shown }
    var lit = false { didSet { if lit != oldValue { for i in icons { i.contentTintColor = NSColor(white: 1, alpha: lit ? 1 : 0.7) } } } }
    private let glass = pane(16, tint: NSColor(srgbRed: 0.13, green: 0.11, blue: 0.1, alpha: 0.45))
    private let icons = ["magnifyingglass", "music.note.list"].map { NSImageView(image: NSImage(systemSymbolName: $0, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 14, weight: .semibold)) ?? NSImage()) }
    override var isFlipped: Bool { true }
    init() {
        super.init(frame: .zero); wantsLayer = true; appearance = NSAppearance(named: .darkAqua); addSubview(glass)
        for i in icons { i.contentTintColor = NSColor(white: 1, alpha: 0.7); addSubview(i) }
        setAccessibilityElement(true); setAccessibilityRole(.button); setAccessibilityLabel(tr("Abrir a biblioteca e a busca"))
    }
    required init?(coder: NSCoder) { nil }
    var act: () -> Void = {}
    override func layout() { super.layout(); glass.frame = bounds; for (n, i) in icons.enumerated() { i.frame = CGRect(x: 4, y: 12 + CGFloat(n) * 36, width: bounds.width - 8, height: 24) } }
    override func hitTest(_ p: NSPoint) -> NSView? { shown && frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) {}
    override func mouseUp(with e: NSEvent) { act() }
    override func accessibilityPerformPress() -> Bool { act(); return true }
}

final class SceneView: NSView {
    /// Commands for the app: playpause, next, volume, open, play, toggleFull...
    var command: (String, Any?) -> Void = { _, _ in }

    // layers, from back to front
    private let stage = Still(), plates = Still(), sleeve = Still(), vinyl = Still(), plane = Still(), spin = Still(), pin = Still(), armLayer = Still(), front = Still(), glow = CAGradientLayer(), weather = Still(), air = Air()
    private let ring = CAShapeLayer(), pill = Still(), dusk = Still(), hours = Still(), wall = Wall(), sign = Still()
    private var shelf: [Still] = []
    let top = TopView(frame: .zero)
    private let bar = Bar(), covers = Covers(), crackle = Crackle()

    private var cam = Camera.wide, arm = Arm(.wide), painter: Painter?, plate: Plate?
    private var baked = CGSize.zero, bakedScale: CGFloat = 0, bakedScene = ""

    // state
    private var s: Info = ["status": "idle"], recents: [Info] = [], displays: [Display] = []
    private var look: Theme { Theme.of(scene) }
    private var scene = "noite", choice = "auto", full = false, wantsCrackle = false
    private var base = 0.0, at = 0.0, holdUntil = 0.0, modeHold = 0.0
    private var card = Card(), art: String?, shelfArt: [String] = [], shelfItem: [Info?] = []

    override var isFlipped: Bool { true }
    override var isOpaque: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true; layer?.backgroundColor = hex(0x0b0f10); layer?.masksToBounds = true
        layer?.insertSublayer(stage, at: 0)
        for l in [plates, wall, sleeve, vinyl, plane, pin, armLayer, front, glow, weather, air, ring, sign, pill, dusk] as [CALayer] { stage.addSublayer(l) }
        plane.addSublayer(spin); spin.minificationFilter = .trilinear; plane.minificationFilter = .trilinear
        glow.type = .radial; glow.startPoint = CGPoint(x: 0.5, y: 0.5); glow.endPoint = CGPoint(x: 1, y: 1)
        dusk.backgroundColor = rgba(6, 5, 6, 0.86); top.dusk.backgroundColor = dusk.backgroundColor; dusk.opacity = 0; dusk.isHidden = true; dusk.addSublayer(hours)
        glow.locations = [0, 0.45, 1]
        ring.fillColor = rgba(255, 220, 174, 0.16); ring.strokeColor = rgba(255, 226, 186, 0.85); ring.opacity = 0; pill.opacity = 0
        weather.isHidden = true
        addSubview(bar); bar.isHidden = true; bar.alphaValue = 0
        bar.send = { [weak self] in self?.press($0) }
        bar.drag = { [weak self] in self?.dragBar($0) }
        bar.home = { [weak self] in self?.seat = nil; UserDefaults.standard.removeObject(forKey: "barra"); self?.placeBar() }
        bar.closed = { [weak self] in self?.lockSpot() }
        bar.track.move = { [weak self] p in guard let self else { return }; bar.time(Double(p) * duration, duration) }
        bar.track.done = { [weak self] p in guard let self else { return }; seek(Double(p) * duration) }
        bar.volume.move = { [weak self] p in self?.setVol(Int((p * 100).rounded())) }
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))
        setCard()
    }
    required init?(coder: NSCoder) { nil }

    // MARK: Size

    private func fit(_ size: CGSize, _ c: Camera) -> (CGFloat, CGPoint) {
        let k = max(size.width / c.W, size.height / c.H)
        var o = CGPoint(x: (size.width - c.W * k) / 2, y: (size.height - c.H * k) * 0.62)
        // landscape photo in a portrait window (or the other way round): the record and the cover stay in the middle
        if c.own != nil, c.tall != (size.height > size.width) { let b = Quad.box(c.sleeve + [c.at(-1, 0), c.at(1, 0)]); o = CGPoint(x: min(0, max(size.width - c.W * k, size.width / 2 - b.midX * k)), y: min(0, max(size.height - c.H * k, size.height / 2 - b.midY * k))) }
        return (k, desk.map { c.dodge(o, k, size, $0) } ?? o)
    }
    override func layout() {
        super.layout()
        placeBar()
        guard bounds.width > 1, bounds.height > 1, let scale = window?.backingScaleFactor else { return }
        let c = look.camera(tall: bounds.height > bounds.width)
        if baked == bounds.size, bakedScale == scale { return }
        if painter != nil, c.name == cam.name, inLiveResize {
            // while the edge is dragged, the finished scene is just stretched; on release, it bakes at the new size
            let (k0, o0) = fit(baked, c), (k1, o1) = fit(bounds.size, c), z = k1 / k0
            stage.setAffineTransform(CGAffineTransform(a: z, b: 0, c: 0, d: z, tx: o1.x - o0.x * z, ty: o1.y - o0.y * z)); return
        }
        bake(animated: false)
    }
    // MARK: Wallpaper

    /// Behind the icons: what the menu bar and the Dock cover. nil outside wallpaper mode.
    private var desk: NSEdgeInsets?
    func wall(_ i: NSEdgeInsets?) {
        if i != nil, desk == nil { bar.popover?.close(); closePanel(); closeLibrary(); hover(nil); showTag(false); hush(true) } // clicks don't reach here
        if i == nil { murmur?.removeFromSuperlayer(); murmur = nil }
        desk = i
        if let p = painter, baked == bounds.size, fit(bounds.size, cam).1 != p.origin { bake(animated: visible) }
    }
    /// With the room covered nothing moves; on battery, the record spins at fewer frames; in Low Power Mode, only it spins.
    var calm = Calm.full {
        didSet {
            guard calm != oldValue else { return }
            if let t = since { angle = (angle + CGFloat((CACurrentMediaTime() - t) / turn) * 2 * .pi).truncatingRemainder(dividingBy: 2 * .pi); since = nil; spin.removeAnimation(forKey: "spin"); spin.setAffineTransform(CGAffineTransform(rotationAngle: angle)) }
            if goal == 1, rate == 1 { spinForever() }
            if !dozing { breathe(); wind() }; creep()
        }
    }
    /// Short message in the room, for whoever just lost sight of the bar.
    private var murmur: CALayer?
    func whisper(_ text: String) {
        guard let p = painter, let desk else { return }
        let (pic, size) = chip(text, 15, 40, p.scale), l = Still(); murmur?.removeFromSuperlayer(); murmur = l
        l.contents = pic; l.opacity = 0; l.frame = CGRect(x: ((bounds.width - size.width) / 2).rounded(), y: (bounds.height - desk.bottom - size.height - 28).rounded(), width: size.width, height: size.height)
        stage.addSublayer(l); fade(l, 1, 0.5)
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { [weak self] in self?.fade(l, 0, 1); DispatchQueue.main.asyncAfter(deadline: .now() + 1.1) { l.removeFromSuperlayer() } }
    }

    // MARK: Place of the bar

    /// Fraction of the free space (0 to 1 on each axis); nil is the default, bottom center.
    private var seat: CGPoint? = UserDefaults.standard.string(forKey: "barra").map(NSPointFromString), lifted: CGPoint?
    /// Area where the bar fits: in full screen, clear of the Dock and the menu bar.
    private var room: CGRect {
        var r = bounds
        if let w = window, let s = w.screen, w.styleMask == .borderless {
            let v = w.frame.intersection(s.visibleFrame), f = w.frame
            if !v.isEmpty { r = CGRect(x: v.minX - f.minX, y: f.maxY - v.maxY, width: v.width, height: v.height) }
        } else { r.origin.y += 28; r.size.height -= 28 }
        return r
    }
    private var seatRoom = CGRect.zero
    func placeBar() {
        seatRoom = room
        let w = min(780, bounds.width - 28), r = seatRoom, free = CGRect(x: r.minX + 14, y: r.minY + 10, width: max(0, r.width - 28 - w), height: max(0, r.height - 20 - 92))
        let p = seat.map { CGPoint(x: free.minX + free.width * $0.x, y: free.minY + free.height * $0.y) } ?? CGPoint(x: free.midX, y: max(free.minY, r.maxY - (r.maxY < bounds.maxY ? 14 : 26) - 92))
        bar.frame = CGRect(x: p.x.rounded(), y: p.y.rounded(), width: w, height: 92); placeLibrary(); placeNews()
    }
    // MARK: New version

    /// Button in the top corner, which comes and goes with the bar.
    private var news: GlassButton?, newsStep = Updater.Step.none
    func setNews(_ step: Updater.Step, _ act: @escaping () -> Void) {
        if case .loading(let n) = step, case .loading = newsStep { newsStep = step; news?.title = tr("Baixando… %@", "\(n)%"); return }
        let fresh = newsStep == .none && step == .ready; newsStep = step; news?.removeFromSuperview(); news = nil
        switch step {
        case .none: return
        case .ready: news = GlassButton("Atualização disponível", icon: "arrow.down.circle.fill", main: true, size: 12, act: act)
        case .loading(let n): news = GlassButton(tr("Baixando… %@", "100%"), size: 12) {}; news?.title = tr("Baixando… %@", "\(n)%")
        case .closing: news = GlassButton("Reiniciando…", size: 12) {}
        case .failed: news = GlassButton("Baixar pelo site", icon: "arrow.up.right", size: 12, act: act)
        }
        guard let news else { return }
        news.appearance = NSAppearance(named: .darkAqua); addSubview(news, positioned: .above, relativeTo: bar); placeNews(); news.isHidden = quiet; news.alphaValue = quiet ? 0 : 1
        if fresh, window?.ignoresMouseEvents == false { wake() } // shows it once, for whoever doesn't touch this screen
    }
    private func placeNews() { news?.frame.origin = CGPoint(x: room.minX + 16, y: room.minY + 12) }
    /// The Dock changes displays along with the mouse: the bar rises when it arrives and drops when it leaves.
    private func followDock() {
        guard !bar.moving, room != seatRoom else { return }
        let from = bar.frame; placeBar(); let to = bar.frame
        guard from != to else { return }
        bar.frame = from
        NSAnimationContext.runAnimationGroup { $0.duration = 0.25; $0.timingFunction = .init(name: .easeOut); bar.animator().frame = to }
    }
    private func dragBar(_ d: CGPoint?) {
        guard let d else { lifted = nil; if let seat { UserDefaults.standard.set(NSStringFromPoint(seat), forKey: "barra") }; return }
        let from = lifted ?? bar.frame.origin; lifted = from
        let r = room, w = bar.frame.width, fw = max(1, r.width - 28 - w), fh = max(1, r.height - 20 - 92)
        var x = min(1, max(0, (from.x + d.x - r.minX - 14) / fw)); let y = min(1, max(0, (from.y + d.y - r.minY - 10) / fh))
        if abs(x - 0.5) * fw < 10 { x = 0.5 } // snaps to the middle
        seat = CGPoint(x: x, y: y); placeBar()
    }
    override func viewDidEndLiveResize() { super.viewDidEndLiveResize(); needsLayout = true }
    override func viewDidChangeBackingProperties() { super.viewDidChangeBackingProperties(); needsLayout = true }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil else { return }
        link?.invalidate(); link = displayLink(target: self, selector: #selector(tick)); link?.add(to: .main, forMode: .common)
        needsLayout = true
        if goal == 1, rate == 1 { spinForever() }
        breathe(); wind()
    }

    /// Prepares the whole scene for this screen size.
    private func bake(animated: Bool, keep: Bool = false) {
        let scale = window?.backingScaleFactor ?? 2, c = look.camera(tall: bounds.height > bounds.width)
        let (k, o) = fit(bounds.size, c)
        let crop = CGRect(x: o.x * scale, y: o.y * scale, width: c.W * k * scale, height: c.H * k * scale)
        guard let p = keep && plate != nil ? plate : Plate(c, look.photo, wash, taste.decor, w: Int((bounds.width * scale).rounded()), h: Int((bounds.height * scale).rounded()), crop: crop) else { return }
        let turned = c.name != cam.name || c.H != cam.H || painter == nil || keep; writtenOf = ""
        cam = c; plate = p; baked = bounds.size; bakedScale = scale; bakedScene = scene
        let paint = Painter(cam: c, plate: p, k: k, origin: o, scale: scale, scene: look.photo, bright: taste.decor.bright); painter = paint
        stage.setAffineTransform(.identity); stage.anchorPoint = .zero; stage.position = .zero; stage.bounds = bounds
        plates.frame = bounds; dusk.frame = bounds; top.plates.frame = bounds; top.dusk.frame = bounds; tone += 1; shine()

        if !keep { lay(p, animated) }

        if turned { arm = Arm(c); armA = target(0) }
        let r0: CGFloat = 0.345, A = c.at(-r0, 0), B = c.at(r0, 0), C = c.at(0, -r0), E = c.at(0, r0), m = k / (2 * r0 * 170)
        plane.bounds = CGRect(x: 0, y: 0, width: 340, height: 340)
        plane.position = CGPoint(x: (C.x + E.x) / 2 * k + o.x, y: (C.y + E.y) / 2 * k + o.y)
        plane.setAffineTransform(CGAffineTransform(a: (B.x - A.x) * m, b: (B.y - A.y) * m, c: (E.x - C.x) * m, d: (E.y - C.y) * m, tx: 0, ty: 0))
        spin.bounds = plane.bounds; spin.position = CGPoint(x: 170, y: 170)
        if let (i, box) = paint.spindle() { pin.contents = i; pin.frame = paint.frame(box) }
        dressOwn()
        glow.actions = ["bounds": NSNull(), "position": NSNull()]
        glow.bounds = CGRect(x: 0, y: 0, width: 1500 * k, height: 1500 * k); glow.position = CGPoint(x: c.lamp.x * k + o.x, y: c.lamp.y * k + o.y)
        glow.isHidden = look.room.day || c.own?.light == false
        while shelf.count > c.shelf.count { shelf.removeLast().removeFromSuperlayer() }
        while shelf.count < c.shelf.count { let l = Still(); stage.insertSublayer(l, below: sleeve); shelf.append(l) }
        if shelfArt.count != shelf.count { shelfArt = Array(repeating: "", count: shelf.count); shelfItem = Array(repeating: nil, count: shelf.count) }
        paintArm(); hover(nil); sign.opacity = 0; offset = min(offset, max(0, lists.count - shelf.count))
        paintSleeve(animated); paintDisc(animated); for i in shelf.indices { paintShelf(i, animated) }; hoverCovers()
        drawShelf(); wind()
    }

    private func lay(_ p: Plate, _ animated: Bool) { for l in [plates, top.plates] { lay(p, l, animated) } }
    private func lay(_ p: Plate, _ plates: CALayer, _ animated: Bool) {
        let fresh = Still(); fresh.frame = bounds; fresh.isOpaque = true; fresh.contents = p.surface
        let old = plates.sublayers ?? []; plates.addSublayer(fresh)
        guard animated else { return old.forEach { $0.removeFromSuperlayer() } }
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = 0; a.duration = 1.6; a.timingFunction = .init(name: .easeInEaseOut); fresh.add(a, forKey: "in")
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.7) { old.forEach { $0.removeFromSuperlayer() } }
    }

    // MARK: Outside themes

    /// What the photo lacks and the app paints, and what passes in front of the record.
    private func dressOwn() {
        guard let p = painter else { return }
        if let (i, box) = p.platter() { vinyl.contents = i; vinyl.frame = p.frame(box) } else { vinyl.contents = nil }
        front.contents = p.foreground(); front.frame = bounds
    }
    /// The theme changed on disk or in the editor. `keep`: the photo is the same, only the pieces moved.
    func refresh(keep: Bool = false) { if painter != nil { bake(animated: !keep && visible && !demo, keep: keep) } }
    /// Editor stage: doesn't react to the mouse or show the player.
    var demo = false
    func sample(_ v: [Verse]) { verses = v; wall.set(v); sing() }

    // MARK: Album color

    private var album: Palette?, albumArt = "", tone = 0, painting = false, again = false
    private var wash: Palette? { (scene == "capa" ? album : look.palette)?.scaled(taste.tint) }
    /// Reads the colors of the current cover; with no cover, keeps the last ones.
    private func readAlbum() {
        guard let url = art, !url.isEmpty, url != albumArt else { return }
        load(url, max: 64) { [weak self] img in
            guard let self, let img, art == url, albumArt != url else { return }
            albumArt = url; let p = Palette(cover: img)
            if p != album { album = p; if scene == "capa" { recolor() } }
        }
    }
    /// Only the photo changes: it is painted off the main thread, so the arm doesn't stutter.
    /// `relit`: the light changed too, so covers, label and arm are redone. While a control slides, one painting waits for the other.
    private func recolor(relit: Bool = false) {
        guard let p = painter else { return }
        if relit { if painting { again = true; return }; painting = true }
        tone += 1
        let mine = tone, c = cam, name = look.photo, w = wash, d = taste.decor, W = p.plate.w, H = p.plate.h
        let crop = CGRect(x: p.origin.x * p.scale, y: p.origin.y * p.scale, width: c.W * p.px, height: c.H * p.px)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let new = Plate(c, name, w, d, w: W, h: H, crop: crop)
            DispatchQueue.main.async {
                guard let self else { return }
                if relit { self.painting = false }
                guard let new, mine == self.tone else { if self.again { self.again = false; self.recolor(relit: true) }; return }
                let paint = Painter(cam: c, plate: new, k: p.k, origin: p.origin, scale: p.scale, scene: name, bright: d.bright)
                self.plate = new; self.painter = paint; self.lay(new, self.visible && !relit); self.shine(relit ? 0.2 : 1.6)
                if let (i, _) = paint.spindle() { self.pin.contents = i }
                self.dressOwn()
                if self.again { self.again = false; return self.recolor(relit: true) }
                if relit { self.paintSleeve(false); self.paintDisc(false); for i in self.shelf.indices { self.paintShelf(i, false) } }
            }
        }
    }
    /// Lamp and lit buttons follow the color.
    private func shine(_ time: Double = 1.6) {
        let d = taste.decor, base = wash?.light ?? cam.own?.lamp ?? NSColor(srgbRed: 1, green: 0.63, blue: 0.27, alpha: 1), far = d.warm < 0 ? NSColor(srgbRed: 0.86, green: 0.92, blue: 1, alpha: 1) : NSColor(srgbRed: 1, green: 0.48, blue: 0.14, alpha: 1)
        let c = base.blended(withFraction: CGFloat(abs(d.warm)) / 100 * 0.7, of: far) ?? base, power = 1 + CGFloat(d.bright) / 100 * (d.bright < 0 ? 0.9 : 0.7)
        CATransaction.begin(); CATransaction.setAnimationDuration(time)
        glow.colors = [c.withAlphaComponent(0.17 * power).cgColor, c.withAlphaComponent(0.06 * power).cgColor, c.withAlphaComponent(0).cgColor]
        CATransaction.commit()
        dressWall()
        bar.accent = wash.map { $0.light.blended(withFraction: 0.25, of: .white) ?? $0.light } ?? Bar.amber
    }

    // MARK: Lyrics

    private let lyrics = Lyrics()
    private var verses: [Verse] = [], versesOf = "", cue: Timer?
    /// How far the lyrics are ahead of the track. The DJ cuts the start of some, and only the listener knows how much.
    private var lag = 0.0
    var wantsWords = false { didSet { guard wantsWords != oldValue else { return }; bar.words.on = wantsWords; versesOf = ""; findWords() } }

    private func dressWall() {
        guard let p = painter else { return }
        let w = cam.wall, day = look.room.day, pane = look.room.pane || cam.own != nil // the window behind, or the person's photo, has lights of its own: it calls for a deeper shadow and less dimmed lines
        wall.frame = CGRect(x: w.minX * p.k + p.origin.x, y: w.minY * p.k + p.origin.y, width: w.width * p.k, height: w.height * p.k)
        let lamp = wash?.light ?? cam.own?.lamp ?? NSColor(srgbRed: 1, green: 0.66, blue: 0.34, alpha: 1), warm = lamp.blended(withFraction: 0.78, of: .white) ?? .white
        let own = cam.own?.ink, soft = own.map { $0.brightnessComponent * (1 - $0.saturationComponent * 0.35) < 0.5 } ?? false // dark lyrics call for a light halo
        wall.dress(ink: (own ?? warm.withAlphaComponent(0.94)).cgColor, halo: soft ? rgba(255, 250, 240, 0.7) : pane ? rgba(6, 8, 14, 0.9) : day ? rgba(20, 30, 26, 0.6) : lamp.withAlphaComponent(0.55).cgColor, size: max(13, (cam.tall ? 50 : 46) * p.k * (cam.own == nil ? 1 : min(1.6, max(0.5, w.width / (cam.tall ? 1140 : 760))))), scale: p.scale, faint: pane ? (0.62, 0.46) : (0.42, 0.24))
    }
    private func findWords() {
        let key = s["key"] as? String ?? "", track = s["status"] as? String == "track"
        guard wantsWords, track, s["talk"] == nil else { versesOf = ""; verses = []; cue?.invalidate(); cue = nil; wall.set([]); return }
        guard key != versesOf else { return }
        versesOf = key; verses = []; lag = 0; wall.set([]); cue?.invalidate(); cue = nil
        let id = key.hasPrefix("spotify:track:") ? String(key.dropFirst(14)) : trackID(s["title"] as? String ?? "", duration / 1000, s["dj"] != nil ? s["artist"] as? String : nil)
        lyrics.get(key, id: id, title: s["title"] as? String ?? "", artist: s["artist"] as? String ?? "", seconds: duration / 1000, cut: s["dj"] != nil) { [weak self] v in
            guard let self, versesOf == key, wantsWords else { return }
            guard let v else { DispatchQueue.main.asyncAfter(deadline: .now() + 20) { [weak self] in if let self, versesOf == key { versesOf = ""; findWords() } }; return }
            verses = v
            if v.isEmpty { // says it and fades
                wall.set([Verse(at: 0, text: tr("Sem letra pra essa música"))]); wall.show(0, animated: false)
                DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self] in if let self, versesOf == key, verses.isEmpty { wall.set([]) } }
            } else { wall.set(v); sing() }
        }
    }
    /// Only for test mode: one line held on the wall.
    func recite(_ lines: [String]) { wall.set(lines.map { Verse(at: 0, text: $0) }); wall.show(lines.count / 2, animated: false) }
    /// Shows the line for this instant and sleeps until the next.
    private func sing() {
        cue?.invalidate(); cue = nil
        guard !verses.isEmpty else { return }
        let t = now + lag + 180, i = (verses.firstIndex { $0.at > t } ?? verses.count) - 1 // lights up a touch early
        wall.show(i, animated: visible)
        guard playing, i + 1 < verses.count else { return }
        let c = Timer(timeInterval: max(0.03, (verses[i + 1].at - t) / 1000 + 0.005), repeats: false) { [weak self] _ in self?.sing() }
        c.tolerance = 0.03; cue = c; RunLoop.main.add(c, forMode: .common)
    }

    // MARK: Settings

    var taste = Taste() {
        didSet {
            guard taste != oldValue else { return }
            crackle.gain = Float(taste.crackle) / 100 * 0.32
            if taste.decor.paint != oldValue.decor.paint { recolor(relit: true) } else if taste.tint != oldValue.tint, wash != nil { recolor() }
            if taste.decor.air != oldValue.decor.air { wind() }
            if taste.title != oldValue.title { let was = card; setCard(); if card != was { paintSleeve(true) } }
            dusk.backgroundColor = rgba(6, 5, 6, CGFloat(taste.dark) / 100); top.dusk.backgroundColor = dusk.backgroundColor
        }
    }
    /// Shows the rest screen for an instant while choosing how dark it gets.
    private var peek: Timer?
    func peekRest() {
        guard !dozing, painter != nil else { return }
        if peek == nil { dusk.isHidden = false; showHour() }
        fade(dusk, 1, 0.2); peek?.invalidate()
        peek = Timer.scheduledTimer(withTimeInterval: 2, repeats: false) { [weak self] _ in
            guard let self else { return }
            peek = nil; guard !dozing else { return }
            minute?.invalidate(); minute = nil; fade(dusk, 0, 0.6)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) { [weak self] in if let self, !dozing, peek == nil { dusk.isHidden = true; hours.contents = nil } }
        }
    }

    // MARK: Rest: paused for a while, the room darkens and becomes a clock

    private var patience = 0.0
    private var sleepy: Bool { patience > 0 }
    private var dozing = false, nap: Timer?, minute: Timer?, forced = false, grace = 0.0
    /// Any sign of life: wakes up and restarts the count.
    private func stir() {
        if dozing {
            if clock < grace { return }
            dozing = false; forced = false; minute?.invalidate(); minute = nil; fade(dusk, 0, 0.6)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) { [weak self] in if let self, !dozing, peek == nil { dusk.isHidden = true; hours.contents = nil } }
            breathe(); wind(); if pinned { DispatchQueue.main.async { [weak self] in self?.wake() } }
        }
        guard sleepy, !playing else { nap?.invalidate(); nap = nil; return }
        if let nap { nap.fireDate = Date(timeIntervalSinceNow: patience); return }
        let t = Timer(timeInterval: patience, repeats: false) { [weak self] _ in self?.nap = nil; self?.doze() }
        t.tolerance = 5; RunLoop.main.add(t, forMode: .common); nap = t
    }
    private func doze() {
        guard forced || sleepy && !playing, !dozing, intro == nil, painter != nil else { return }
        closePanel(); closeLibrary(); dozing = true; showTag(false); hover(nil); hush(true); dusk.isHidden = false; fade(dusk, 1, 4); showHour()
        DispatchQueue.main.asyncAfter(deadline: .now() + 4.2) { [weak self] in // nothing moves underneath
            guard let self, dozing else { return }
            weather.removeAllAnimations(); top.weather.removeAllAnimations(); air.calm(); top.air.calm(); glow.removeAnimation(forKey: "breathe"); for l in shelf { l.removeAnimation(forKey: "drift"); l.removeAnimation(forKey: "tilt") }
        }
    }
    /// Asked from the menu, even while playing. The mouse is still moving, so it only wakes things after an instant.
    func restNow() { guard !dozing else { return }; forced = true; grace = clock + 2500; doze() }
    private func fade(_ l: CALayer, _ to: Float, _ d: Double) {
        if l === dusk { fade(top.dusk, to, d) }
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = l.presentation()?.opacity ?? l.opacity; a.duration = d; a.timingFunction = .init(name: .easeInEaseOut)
        l.opacity = to; l.add(a, forKey: "o")
    }
    /// Once a minute the time changes place, so it doesn't burn into the screen.
    private func showHour() {
        let t = Timer(timeInterval: 60.2 - Date().timeIntervalSince1970.truncatingRemainder(dividingBy: 60), repeats: false) { [weak self] _ in self?.showHour() }
        minute?.invalidate(); minute = t; RunLoop.main.add(t, forMode: .common)
        guard visible || hours.contents == nil, let p = painter else { return }
        let f = DateFormatter(); f.locale = Tongue.locale
        func say(_ format: String, _ size: CGFloat, _ w: NSFont.Weight, _ a: CGFloat) -> NSAttributedString {
            f.dateFormat = format
            return NSAttributedString(string: f.string(from: Date()), attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: size, weight: w), .foregroundColor: NSColor(srgbRed: 1, green: 0.95, blue: 0.88, alpha: a)])
        }
        let u = min(bounds.width, bounds.height), big = say(Tongue.hour, u * 0.2, .thin, 0.95), small = say(Tongue.english ? "EEEE, MMMM d" : "EEEE, d 'de' MMMM", max(12, u * 0.026), .regular, 0.65), b = big.size(), s = small.size()
        let size = CGSize(width: ceil(max(b.width, s.width)) + 8, height: ceil(b.height + s.height)), sc = p.scale
        let pic = sheet(Int(size.width * sc), Int(size.height * sc)) { c in
            c.scaleBy(x: sc, y: sc)
            let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true)
            big.draw(at: CGPoint(x: (size.width - b.width) / 2, y: 0)); small.draw(at: CGPoint(x: (size.width - s.width) / 2, y: b.height)); NSGraphicsContext.current = old
        }
        let room = CGSize(width: max(0, bounds.width - size.width), height: max(0, bounds.height - size.height))
        let to = CGRect(x: (room.width * .random(in: 0.25...0.75)).rounded(), y: (room.height * .random(in: 0.25...0.7)).rounded(), width: size.width, height: size.height)
        func put() { hours.contents = pic; hours.frame = to; hours.opacity = 1 }
        guard hours.contents != nil else { return put() }
        fade(hours, 0, 0.8)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.85) { [weak self] in guard let self else { return }; put(); hours.opacity = 0; fade(hours, 1, 1.2) }
    }

    // MARK: Covers

    /// Changes with a fade; in the end only one image is left.
    private func swap(_ l: CALayer, _ img: IOSurface?, _ frame: CGRect? = nil, _ animated: Bool, slide: CGFloat = 0) {
        if let frame { l.frame = frame }
        let old = l.sublayers ?? []
        guard let img else { old.forEach { $0.removeFromSuperlayer() }; return }
        let new = Still(); new.frame = l.bounds; new.contents = img; new.minificationFilter = l.minificationFilter; l.addSublayer(new)
        old.forEach { $0.frame = l.bounds }
        guard animated, visible else { old.forEach { $0.removeFromSuperlayer() }; return }
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = 0; a.duration = slide == 0 ? 0.75 : 0.28; a.timingFunction = .init(name: .easeInEaseOut); new.add(a, forKey: "in")
        if slide != 0 {
            let m = CABasicAnimation(keyPath: "position.x"); m.fromValue = new.position.x + slide; m.duration = 0.38; m.timingFunction = .init(controlPoints: 0.2, 0.8, 0.2, 1); new.add(m, forKey: "slide")
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { old.forEach { $0.removeFromSuperlayer() } }
    }
    private var visible: Bool { window?.occlusionState.contains(.visible) == true }

    private func paintSleeve(_ animated: Bool) {
        let url = art ?? ""
        load(url, max: Int(620 * (painter?.px ?? 1))) { [weak self] img in
            guard let self, (art ?? "") == url, let p = painter, let (i, box) = p.cover(img, cam.sleeve, card: card) else { return }
            swap(sleeve, i, p.frame(box), animated)
        }
    }
    private func paintDisc(_ animated: Bool) {
        let url = art ?? ""
        load(url, max: 300) { [weak self] img in
            guard let self, (art ?? "") == url else { return }
            swap(spin, painter?.disc(img), nil, animated)
        }
    }
    private func paintShelf(_ i: Int, _ animated: Bool, slide: CGFloat = 0) {
        let url = shelfArt[i]
        guard !url.isEmpty || shelfItem[i] != nil else { swap(shelf[i], nil, nil, false); return }
        load(url, max: Int(320 * (painter?.px ?? 1))) { [weak self] img in
            guard let self, shelfArt.indices.contains(i), shelfArt[i] == url, let p = painter, let (pic, box) = p.cover(img, cam.shelf[i]) else { return }
            swap(shelf[i], pic, p.frame(box), animated, slide: slide)
        }
    }
    /// If the network fails, shows the default cover and tries again shortly.
    private func load(_ url: String, max: Int, _ done: @escaping (CGImage?) -> Void) {
        guard !url.isEmpty else { return done(nil) }
        covers.get(url, max: Swift.max(64, max)) { [weak self] img in
            done(img)
            if img == nil { DispatchQueue.main.asyncAfter(deadline: .now() + 5) { self?.covers.get(url, max: Swift.max(64, max)) { if let i = $0 { done(i) } } } }
        }
    }

    func setShelf(_ l: [Info]) { recents = l; drawShelf(); stock() }
    /// The track's Spotify code, if it has already been through here.
    var trackID: (String, Double, String?) -> String? = { _, _, _ in nil }

    // MARK: Shelf: recents or the chosen collection

    private var own: [Crate] = [], line: [Info] = [], crate = UserDefaults.standard.string(forKey: "caixa") ?? "playlists", offset = 0, roll: CGFloat = 0, source: CGRect?, tagHot = -1, tagKey = ""
    private(set) var library: Library?
    var tracks: (Info, Int, @escaping (Fetch) -> Void) -> Void = { _, _, _ in }
    /// What's on the shelf: "recentes" (recents), "caixa" (the chosen collection) or "fila" (queue).
    private var face = UserDefaults.standard.string(forKey: "prateleira") ?? (UserDefaults.standard.bool(forKey: "playlists") ? "caixa" : "recentes")
    private var nonSpotify: Bool {
        if let src = s["source"] as? String { return src == "music" || src == "youtube" }
        let a = s["app"] as? String; return a != nil && a != "Spotifast" && a != "Spotify"
    }
    private var crates: [Crate] {
        // without Spotifast, the recents are what Discko itself saw playing
        if nonSpotify { return [Crate(id: "recentes", title: "Recentes", items: recents)] }
        let seen = recents.filter { !($0["uri"] as? String ?? "").isEmpty }
        return own.contains { $0.id == "recentes" } || seen.isEmpty ? own : [Crate(id: "recentes", title: "Recentes", items: seen)] + own
    }
    /// Spotify account: nil until connected.
    var account: Account? { didSet { stock() } }
    /// The queue moved: the covers slide along.
    func setLine(_ l: [Info]) {
        guard l.map({ $0["uri"] as? String }) != line.map({ $0["uri"] as? String }) else { return }
        let step = line.dropFirst().first?["uri"] as? String == l.first?["uri"] as? String ? 1 : 0; line = l; stock()
        if face == "fila" { offset = 0; hover(nil); drawShelf(slide: step) }
    }
    func showLine() { openLibrary("fila") }
    private var chosen: Crate? { let l = crates.filter { $0.id != "recentes" }; return l.first { $0.id == crate } ?? l.first }
    private var lists: [Info] { face == "fila" ? line : chosen?.items ?? [] }
    /// Collections only make sense with Spotifast or Spotify.
    private var canBrowse: Bool { (chosen != nil || account != nil) && !nonSpotify }
    private var onLists: Bool { face != "recentes" && canBrowse && !lists.isEmpty }
    func setCrates(_ l: [Crate]) { own = l; stock(); offset = min(offset, max(0, lists.count - shelf.count)); drawShelf() }

    /// Area of the shelf with the tag right below, in window points.
    private var shelfZone: CGRect { if cam.shelf.isEmpty { return .zero }; let b = cam.shelf.map { quad($0).boundingBox }.reduce(CGRect.null) { $0.union($1) }; return CGRect(x: b.minX - 8, y: b.minY - 4, width: b.width + 16, height: tagFrame.maxY + 6 - b.minY + 4) }
    private var tagIDs: [String] { ["recentes"] + (chosen == nil ? [] : ["caixa"]) + ["fila", "tudo"] }
    private var tagWords: [String] { tagIDs.map { tr($0 == "caixa" ? chosen?.title ?? "" : $0 == "fila" ? "Fila" : $0 == "tudo" ? "Ver tudo" : "Recentes") } }
    private var tagParts: [CGFloat] { tagWords.map { ceil(($0 as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 12, weight: .semibold)]).width) + 24 } }
    private var tagFrame: CGRect {
        guard let p = painter, let last = cam.shelf.last else { return .zero }
        let w = tagParts.reduce(0, +) + 6, right = last[1].x * p.k + p.origin.x, under = (last[2].y + (cam.tall ? 42 : 36)) * p.k + p.origin.y + 6
        return CGRect(x: max(8, right - w).rounded(), y: under.rounded(), width: w, height: 30)
    }
    private func tagPart(_ p: CGPoint) -> Int? {
        guard sign.opacity > 0, tagFrame.contains(p) else { return nil }
        var x = tagFrame.minX + 3; for (i, w) in tagParts.enumerated() { x += w; if p.x < x { return i } }
        return tagParts.count - 1
    }
    // MARK: Handle on the right: resting the mouse on it opens the library, leaving closes it

    private let edge = Edge()
    private var glimpse = false, dwell: Timer?, leave: Timer?, ready = true
    private var mouse: CGPoint { window.map { convert($0.mouseLocationOutsideOfEventStream, from: nil) } ?? .zero }
    private func showEdge(_ on: Bool) {
        let on = on && intro == nil && library == nil && panel == nil && !dozing && painter != nil, r = room
        if edge.superview == nil { edge.alphaValue = 0; edge.isHidden = true; addSubview(edge); edge.act = { [weak self] in guard let self else { return }; source = edge.frame; openLibrary(search: true) } }
        edge.frame = CGRect(x: r.maxX - 38, y: r.minY + 78, width: 32, height: 84)
        guard on != edge.shown else { return }
        edge.shown = on; if on { edge.isHidden = false } else { dwell?.invalidate(); dwell = nil; edge.lit = false }
        NSAnimationContext.runAnimationGroup({ $0.duration = 0.22; edge.animator().alphaValue = on ? 1 : 0 }, completionHandler: { [weak self] in if let self, !edge.shown { edge.isHidden = true } })
    }
    private func onEdge(_ p: CGPoint) -> Bool { edge.shown && CGRect(x: edge.frame.minX - 4, y: edge.frame.minY - 6, width: bounds.maxX - edge.frame.minX + 4, height: edge.frame.height + 12).contains(p) }
    private func feel(_ p: CGPoint) {
        let at = onEdge(p); edge.lit = at; if !at { ready = true }
        if at, ready, NSEvent.pressedMouseButtons == 0 {
            if dwell == nil { dwell = Timer.scheduledTimer(withTimeInterval: 0.18, repeats: false) { [weak self] _ in guard let self else { return }; dwell = nil; if onEdge(mouse), inside { pull() } } }
        } else { dwell?.invalidate(); dwell = nil }
        if glimpse { near(p) ? { leave?.invalidate(); leave = nil }() : drift() }
    }
    private func near(_ p: CGPoint) -> Bool { library.map { CGRect(x: $0.frame.minX - 24, y: $0.frame.minY - 24, width: bounds.maxX - $0.frame.minX + 24, height: $0.frame.height + 48).contains(p) } ?? false }
    private func pull() { source = edge.frame; openLibrary(); glimpse = library != nil }
    /// The mouse left: closes, unless the person is searching or dragging.
    private func drift() {
        guard leave == nil else { return }
        leave = Timer.scheduledTimer(withTimeInterval: 0.45, repeats: false) { [weak self] _ in
            guard let self else { return }; leave = nil
            guard glimpse, let l = library, !(near(mouse) && inside) else { return }
            if l.searching { return }; if NSEvent.pressedMouseButtons != 0 { return drift() }
            closeLibrary()
        }
    }
    private func showTag(_ on: Bool, hot: Int = -1) {
        showEdge(on)
        let on = on && canBrowse && intro == nil && library == nil && panel == nil && !dozing
        if on, let p = painter, sign.opacity == 0 || tagKey != "\(tagWords)\(onLists)\(face)\(hot)\(tagFrame)" {
            tagHot = hot; tagKey = "\(tagWords)\(onLists)\(face)\(hot)\(tagFrame)"; let f = tagFrame, sc = p.scale, parts = tagParts, on = onLists ? tagIDs.firstIndex(of: face) ?? 0 : 0
            sign.frame = f
            sign.contents = sheet(Int(f.width * sc), Int(f.height * sc)) { c in
                c.scaleBy(x: sc, y: sc); let r = CGRect(origin: .zero, size: f.size).insetBy(dx: 0.5, dy: 0.5)
                c.addPath(CGPath(roundedRect: r, cornerWidth: 14, cornerHeight: 14, transform: nil)); c.setFillColor(rgba(24, 19, 17, 0.8)); c.fillPath()
                c.addPath(CGPath(roundedRect: r, cornerWidth: 14, cornerHeight: 14, transform: nil)); c.setStrokeColor(rgba(255, 255, 255, 0.2)); c.setLineWidth(1); c.strokePath()
                let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true); var x: CGFloat = 3
                for (i, w) in parts.enumerated() {
                    if i == on || i == hot { c.addPath(CGPath(roundedRect: CGRect(x: x, y: 3.5, width: w, height: 23), cornerWidth: 11.5, cornerHeight: 11.5, transform: nil)); c.setFillColor(rgba(255, 236, 210, i == on ? 0.24 : 0.12)); c.fillPath() }
                    let t = NSAttributedString(string: self.tagWords[i], attributes: [.font: NSFont.systemFont(ofSize: 12, weight: .semibold), .foregroundColor: NSColor(white: 1, alpha: i == on || i == hot ? 1 : 0.66)]), z = t.size()
                    t.draw(at: CGPoint(x: x + (w - z.width) / 2, y: (f.height - z.height) / 2)); x += w
                }
                NSGraphicsContext.current = old
            }
        }
        if (sign.opacity > 0) != on { fade(sign, on ? 1 : 0, 0.2) }
    }
    private func pressTag(_ i: Int) {
        guard tagIDs.indices.contains(i) else { return }
        source = CGRect(x: tagFrame.minX + tagParts.prefix(i).reduce(3, +), y: tagFrame.minY, width: tagParts[i], height: tagFrame.height)
        switch tagIDs[i] {
        case "tudo": openLibrary()
        case "fila": turn(to: "fila"); command("line", nil); if line.isEmpty { openLibrary("fila") } // empty or without an account: the panel explains
        case let f: turn(to: f)
        }
        showTag(true, hot: i)
    }
    private func turn(to f: String) { face = f; UserDefaults.standard.set(f, forKey: "prateleira"); offset = 0; drawShelf() }
    /// One step per record; the covers slide in place.
    private func rollShelf(_ e: NSEvent) {
        let d = abs(e.scrollingDeltaX) > abs(e.scrollingDeltaY) ? (face == "fila" ? -e.scrollingDeltaX : e.scrollingDeltaX) : e.scrollingDeltaY
        roll -= d * (e.hasPreciseScrollingDeltas ? 1 : 40)
        guard abs(roll) >= 40 else { return }
        let step = roll > 0 ? 1 : -1, to = max(0, min(lists.count - shelf.count, offset + step)); roll -= CGFloat(step * 40)
        if to != offset { offset = to; hover(nil); drawShelf(slide: step) } else { roll = 0 }
    }
    // MARK: Welcome and settings, on top of the room

    private(set) var intro: Intro?, panel: Panel?
    var palette: Palette? { album }
    /// The language changed: rewrites what was already on screen.
    func retell() {
        bar.retell(); edge.setAccessibilityLabel(tr("Abrir a biblioteca e a busca")); top.tell(force: true)
        let before = card; setCard(); if card != before { paintSleeve(true) }
    }
    func openIntro(_ a: App, _ p: Intro.Page) {
        closePanel(); closeLibrary(); if let intro { return intro.go(p) }
        hover(nil); showTag(false); hush(true)
        let v = Intro(a, frame: bounds, page: p) { [weak self, weak a] in self?.closeIntro(); a?.introLeft() }
        intro = v; addSubview(v); v.alphaValue = p == .hello ? 1 : 0
        if p != .hello { NSAnimationContext.runAnimationGroup { $0.duration = 0.5; v.animator().alphaValue = 1 } }
        window?.makeFirstResponder(self)
    }
    func closeIntro() {
        guard let v = intro else { return }
        intro = nil; v.quiet(); window?.makeFirstResponder(self); lockSpot()
        NSAnimationContext.runAnimationGroup({ $0.duration = 1.1; v.animator().alphaValue = 0 }, completionHandler: { v.removeFromSuperview() })
        swing(viaRest: true); if pinned { wake() } // the arm lands when the room appears
    }
    func openPanel(_ a: App) {
        guard panel == nil, intro == nil, !dozing else { return closePanel() }
        closeLibrary(); hover(nil); showTag(false); bar.popover?.close()
        let r = room, v = Panel(a, height: min(r.height - 28, 760)) { [weak self] in self?.closePanel() }; panel = v
        v.autoresizingMask = [.minXMargin, .maxYMargin]; v.frame.origin = CGPoint(x: r.maxX - v.frame.width - 14, y: r.minY + 14); addSubview(v)
        v.wantsLayer = true; showModes(); bloom(v, button(bar.gear))
    }
    func closePanel() {
        guard let v = panel else { return }
        panel = nil; showModes(); lockSpot(); wilt(v, button(bar.gear))
    }
    /// Pinned player: no longer hides on its own.
    private var pinned = UserDefaults.standard.bool(forKey: "fixo")
    func pin(_ on: Bool) { pinned = on; UserDefaults.standard.set(on, forKey: "fixo"); showModes(); wake() }

    // MARK: Panels that grow out of the button

    /// The button the panel comes out of; nil if the player is hidden.
    private func button(_ b: IconButton) -> CGRect? { bar.isHidden || b.isHidden ? nil : bar.convert(b.frame, to: self) }
    /// Shrinks the piece until it fits the given rectangle.
    private func squeeze(_ v: NSView, _ to: CGRect) -> CATransform3D {
        guard let l = v.layer, v.frame.width > 0, v.frame.height > 0 else { return CATransform3DIdentity }
        let f = v.frame, a = l.anchorPoint, sx = to.width / f.width, sy = to.height / f.height
        let x = to.midX - (f.minX + a.x * f.width) - sx * (0.5 - a.x) * f.width, y = to.midY - (f.minY + a.y * f.height) - sy * (0.5 - a.y) * f.height
        return CATransform3DScale(CATransform3DMakeTranslation(x, y, 0), sx, sy, 1)
    }
    private func bloom(_ v: NSView, _ from: CGRect?) {
        v.alphaValue = 0; NSAnimationContext.runAnimationGroup { $0.duration = 0.16; v.animator().alphaValue = 1 }
        guard let l = v.layer, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        let to = from ?? CGRect(x: v.frame.maxX - 60, y: v.frame.minY + 10, width: 50, height: 50)
        spring(l, "transform", NSValue(caTransform3D: squeeze(v, to)), NSValue(caTransform3D: CATransform3DIdentity), stiff: 230, damp: 25)
        for x in v.subviews.dropFirst() { // the glass opens first, the content appears right after
            x.wantsLayer = true; let o = CABasicAnimation(keyPath: "opacity"); o.fromValue = 0; o.duration = 0.25; o.beginTime = CACurrentMediaTime() + 0.12; o.fillMode = .backwards; x.layer?.add(o, forKey: "in")
        }
    }
    private func wilt(_ v: NSView, _ to: CGRect?) {
        if let l = v.layer, let to, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            let a = CABasicAnimation(keyPath: "transform"); a.fromValue = NSValue(caTransform3D: l.presentation()?.transform ?? l.transform); a.toValue = NSValue(caTransform3D: squeeze(v, to)); a.duration = 0.26
            a.timingFunction = .init(controlPoints: 0.5, 0, 0.75, 0.4); a.fillMode = .forwards; a.isRemovedOnCompletion = false; l.add(a, forKey: "transform")
        }
        NSAnimationContext.runAnimationGroup({ $0.duration = 0.24; v.animator().alphaValue = 0 }, completionHandler: { v.removeFromSuperview() })
    }

    // MARK: Library

    /// Opens the panel on the right. Without saying which, on the collection that is on the shelf.
    func openLibrary(_ tab: String? = nil, search: Bool = false) {
        guard intro == nil, painter != nil else { return }
        if dozing { stir() }; closePanel(); glimpse = false
        let to = tab ?? (face == "caixa" ? chosen?.id : face == "fila" ? "fila" : crates.first { $0.id == "playlists" }?.id) ?? "recentes"
        if library == nil {
            hover(nil); bar.popover?.close()
            let l = Library(covers: covers, tab: to, act: .init(pick: { [weak self] in self?.rouse(); self?.command("pick", $0) }, find: { [weak self] in self?.rouse(); self?.command("find", [$0, $1]) }, close: { [weak self] in self?.closeLibrary() },
                turned: { [weak self] id in // the shelf follows the open collection
                    guard let self else { return }
                    if id == "fila" { command("line", nil) } else if id != "recentes" { crate = id; UserDefaults.standard.set(id, forKey: "caixa") }
                    turn(to: id == "fila" || id == "recentes" ? id : "caixa")
                }, connect: { [weak self] in self?.command($0 ? "reconnect" : "connect", nil) }, busy: { [weak self] in self?.stir() }, tracks: { [weak self] in self?.tracks($0, $1, $2) }))
            library = l; stock(); placeLibrary(); l.layoutSubtreeIfNeeded(); addSubview(l) /* already born with the list and at the right size */; l.alphaValue = 0; showTag(false); l.resized = { [weak self] in self?.placeLibrary(animated: true) }
            bloom(l, source ?? button(search ? bar.find : bar.queue)); l.cascade(0.12)
        } else if tab != nil { library?.open(to) }
        if to == "fila" { command("line", nil) }
        if search { library?.focus() }; showModes()
    }
    private func closeLibrary() {
        guard let l = library else { return }
        library = nil; ready = !CGRect(x: edge.frame.minX - 4, y: edge.frame.minY - 6, width: 60, height: edge.frame.height + 12).contains(mouse) /* closed with the mouse on the tab: only reopens if it leaves and comes back */; showModes(); lockSpot(); window?.makeFirstResponder(self); wilt(l, glimpse ? edge.frame : button(bar.queue)); source = nil; glimpse = false; leave?.invalidate(); leave = nil
    }
    /// Hands the panel whatever is new.
    private func stock() {
        guard let l = library else { return }
        if (account != nil && !nonSpotify) != (l.act.remote != nil) {
            l.act.remote = account == nil || nonSpotify ? nil : { [weak self] in self?.account?.search($0, $1) }
            l.act.enqueue = account == nil || nonSpotify ? nil : { [weak self] in self?.command("enqueue", $0) }
        }
        let now: Info? = s["status"] as? String == "track" ? ["title": s["title"] ?? "", "artist": s["artist"] ?? "", "art": s["art"] ?? "", "agora": true] : nil
        let other = nonSpotify ? (s["source"] as? String == "youtube" ? "YouTube Music" : (s["app"] as? String ?? "Apple Music")) : nil
        l.show(crates, line: line, now: now, otherApp: other)
    }
    /// On the right, without covering the player when both want the same corner.
    private func placeLibrary(animated: Bool = false) {
        guard let l = library else { return }
        let r = room, x = max(r.minX + 8, r.maxX - Library.width - 14); var h = min(r.height - 28, 760)
        if bar.frame.maxX > x - 8, bar.frame.midY > r.midY, bar.frame.minY - r.minY - 28 >= 300 { h = min(h, bar.frame.minY - r.minY - 28) }
        let to = CGRect(x: x, y: r.minY + 14, width: min(Library.width, r.width - 16), height: max(240, min(h, l.fits)))
        guard animated, l.frame != to else { l.frame = to; return }
        NSAnimationContext.runAnimationGroup { $0.duration = 0.28; $0.timingFunction = .init(controlPoints: 0.2, 0.8, 0.2, 1); l.animator().frame = to }
    }

    private func drawShelf(slide: Int = 0) {
        if sign.opacity > 0 { showTag(true, hot: tagHot) } // the collection's name may have changed
        if onLists {
            let gap = shelf.count > 1 ? quad(cam.shelf[1]).boundingBox.minX - quad(cam.shelf[0]).boundingBox.minX : 0
            let back = face == "fila" // the next one goes on the right, near the record, and the following ones go to the left
            for i in shelf.indices {
                let n = offset + (back ? shelf.count - 1 - i : i), r = n < lists.count ? lists[n] : nil, url = r?["art"] as? String ?? "", was = shelfItem[i]?["uri"] as? String
                shelfItem[i] = r
                if shelfArt[i] != url || was != r?["uri"] as? String { shelfArt[i] = url; paintShelf(i, true, slide: CGFloat(back ? -slide : slide) * gap) }
            }
            return
        }
        func norm(_ x: Any?) -> String { (x as? String ?? "").trimmingCharacters(in: .whitespaces).lowercased() }
        let list = recents.filter { $0["art"] as? String != s["art"] as? String && norm($0["album"]) != norm(s["album"]) }
        for i in shelf.indices {
            let n = shelf.count - 1 - i, r = n < list.count ? list[n] : nil, url = r?["art"] as? String ?? "" // the newest goes on the right
            let blank = shelfItem[i] != nil && r == nil
            shelfItem[i] = r
            if shelfArt[i] != url || blank { shelfArt[i] = url; paintShelf(i, true) }
        }
    }

    private func setCard() {
        func same(_ a: String, _ b: String) -> Bool { a.trimmingCharacters(in: .whitespaces).lowercased() == b.trimmingCharacters(in: .whitespaces).lowercased() }
        let t = s["title"] as? String ?? "", a = s["artist"] as? String ?? "", b = s["album"] as? String ?? ""
        switch s["status"] as? String {
        case "track": card = !taste.title ? Card() : asleep && clock < opening ? Card(title: t, artist: tr("Abrindo o %@…", s["app"] as? String ?? "app")) : Card(title: t, artist: a, album: same(b, t) || same(b, a) ? "" : b) // an album of the same name isn't repeated
        case "denied": card = Card(title: tr("Falta uma permissão"), artist: tr("Ajustes → Privacidade e Segurança → Automação → Discko → %@", s["app"] as? String == "Apple Music" ? tr("Música") : "Spotify"))
        default: let a = s["app"] as? String ?? "Spotifast"; card = Card(title: tr("Escolha um disco"), artist: s["closed"] as? Bool == true ? tr("Clique aqui pra abrir o %@", a == "Apple Music" ? tr("Música") : a) : tr("Dê o play no %@ e ele toca aqui", a == "Apple Music" ? tr("Música") : a))
        }
    }

    // MARK: State coming from the player

    private var clock: Double { CACurrentMediaTime() * 1000 }
    /// The music app is closed: the track stays stopped until someone presses play.
    private var asleep: Bool { s["closed"] as? Bool ?? false }
    private var opening = 0.0
    private func rouse() { if asleep { opening = clock + 20000; setCard(); paintSleeve(true) } }
    private var duration: Double { Double(s["duration"] as? Int ?? 0) }
    private var playing: Bool { s["playing"] as? Bool ?? false }
    private var now: Double { max(0, min(duration, base + (playing ? clock - at : 0))) }
    private func setPos(_ ms: Double) { base = ms; at = clock; sing(); if !quiet, !bar.track.dragging { bar.time(now, duration) } }

    func update(_ n: Info) {
        let t = clock, isTrack = n["status"] as? String == "track"
        func differs(_ k: String) -> Bool { n[k] as? String != s[k] as? String }
        let changed = differs("key") || differs("status"), differsApp = differs("app")
        if let v = n["volume"] as? Int, t > volHold { vol = v; volSent = v; if v > 0 { lastVol = v }; bar.show(volume: v) }
        if !changed, t < holdUntil { return } // just clicked: a late reading doesn't undo it
        let newArt = differs("art"), was = playing, pos = now, real = Double(n["position"] as? Int ?? 0), old = s, before = card
        s = n; s["playing"] = was
        if changed, case .name = hot { hover(nil) }
        if !changed, t < modeHold { for k in ["shuffle", "repeat", "liked"] { s[k] = old[k] } }
        if changed { setPos(real) } else { base = pos; at = t }
        setCard(); showModes()
        let url = isTrack ? n["art"] as? String ?? "" : art ?? "", moved = url != art
        art = url
        if moved || card != before { paintSleeve(true) }
        if moved { paintDisc(true); readAlbum() }
        if changed, !forced { stir() }
        if changed || newArt || differsApp { drawShelf(); stock() }
        let jumped = !changed && abs(real - pos) > 1600
        if jumped || !changed && abs(real - pos) > 300 { setPos(real) } // the lyrics need the right time
        if changed { findWords() }
        let flipped = setPlaying(n["playing"] as? Bool ?? false)
        if !flipped, playing, changed || jumped { swing(viaRest: changed) }
    }
    @discardableResult private func setPlaying(_ on: Bool) -> Bool {
        guard playing != on else { return false }
        setPos(now); s["playing"] = on; sing(); pace()
        bar.play.icon(on ? "pause.fill" : "play.fill")
        goal = on ? 1 : 0; if on != (rate == 1) || !on { ramp() }
        swing(viaRest: false); crackle.on = wantsCrackle && on; stir()
        return true
    }
    private var isTrack: Bool { s["status"] as? String == "track" }
    private var hasVolume: Bool { !isTrack || s["volume"] != nil }
    private var hasShuffle: Bool { !isTrack || s["shuffle"] != nil }
    private var hasRepeat: Bool { !isTrack || s["repeat"] != nil }
    private var canSeek: Bool { (s["canSeek"] as? Bool ?? true) && duration > 0 && !asleep }
    private var canNext: Bool { !isTrack || (s["canNext"] as? Bool ?? true) }
    private var canPrev: Bool { !isTrack || (s["canPrev"] as? Bool ?? true) }

    private func showModes() {
        bar.queue.on = library != nil; bar.gear.on = panel != nil; bar.pin.on = pinned; bar.pin.icon(pinned ? "pin.fill" : "pin")
        bar.outlet = s["app"] as? String == "Spotifast" && s["status"] as? String == "track" ? s["device"] as? String ?? "" : nil
        bar.dj = s["dj"] != nil; bar.vibe.isEnabled = s["talk"] == nil; bar.vibe.alphaValue = s["talk"] == nil ? 1 : 0.45
        bar.hasVolume = hasVolume; bar.hasShuffle = hasShuffle; bar.hasRepeat = hasRepeat
        bar.track.enabled = canSeek
        bar.next.isEnabled = canNext; bar.next.alphaValue = canNext ? 1 : 0.35
        bar.previous.isEnabled = canPrev; bar.previous.alphaValue = canPrev ? 1 : 0.35
        bar.shuffle.on = s["shuffle"] as? Bool ?? false
        let r = s["repeat"] as? String ?? "off"; bar.again.on = r != "off"; bar.again.icon(r == "track" ? "repeat.1" : "repeat")
        let liked = s["liked"] as? Bool; bar.like.on = liked ?? false; bar.like.icon(liked == true ? "heart.fill" : "heart")
        if bar.like.isHidden != (liked == nil) { bar.like.isHidden = liked == nil; bar.needsLayout = true }
    }
    func configure(scene n: String, choice c: String, crackle on: Bool, full f: Bool, rest: Double = 0, displays d: [Display]) {
        if rest != patience { patience = rest; stir() }
        choice = c; full = f; displays = d; placeBar(); wantsCrackle = on; crackle.on = on && playing
        bar.full.icon(f ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
        let turned = n != scene; scene = n
        if turned, painter != nil { bake(animated: visible); breathe() }
        if pinned, quiet, !dozing, painter != nil { showModes(); wake() } // the periodic refresh must not end the rest clock
    }

    // MARK: Record and arm

    private var link: CADisplayLink?, last = 0.0
    private var rate: CGFloat = 0, goal: CGFloat = 0, angle: CGFloat = 0, since: Double?
    private var armA: CGFloat = 0, armH: CGFloat = 0, moves: [(Double, () -> (CGFloat) -> Void)] = [], move: ((CGFloat) -> Void)?, began = 0.0
    private let turn = 2.4 // seconds per turn

    private func ramp() {
        if let t = since { angle = (angle + CGFloat((CACurrentMediaTime() - t) / turn) * 2 * .pi).truncatingRemainder(dividingBy: 2 * .pi); since = nil; spin.removeAnimation(forKey: "spin") }
        spin.setAffineTransform(CGAffineTransform(rotationAngle: angle)); wakeLink()
    }
    /// At normal speed macOS does the spinning; the app sleeps.
    private func spinForever() {
        guard calm != .still else { return }
        if let t = since { angle += CGFloat((CACurrentMediaTime() - t) / turn) * 2 * .pi }
        since = CACurrentMediaTime()
        let a = CABasicAnimation(keyPath: "transform.rotation.z"); a.fromValue = angle; a.toValue = angle + 2 * .pi; a.duration = turn; a.repeatCount = .infinity
        a.isRemovedOnCompletion = false; a.preferredFrameRateRange = calm == .full ? CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60) : CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
        spin.add(a, forKey: "spin")
    }
    private func wakeLink() { if link?.isPaused == true || last == 0 { last = CACurrentMediaTime() }; link?.isPaused = false }
    @objc private func tick() {
        let t = CACurrentMediaTime(), dt = max(0, min(0.05, t - last)); last = t
        if rate != goal {
            rate += (goal - rate) * (1 - exp(-CGFloat(dt) / (goal > 0 ? 0.38 : 0.55)))
            if abs(goal - rate) < 0.012 { rate = goal }
            angle += rate * CGFloat(dt / turn) * 2 * .pi
            spin.setAffineTransform(CGAffineTransform(rotationAngle: angle))
            if rate == 1 { since = nil; spinForever() }
        }
        if let (ms, start) = moves.first {
            if move == nil { move = start(); began = t }
            let p = min(1, CGFloat((t - began) * 1000 / ms)), e = p < 0.5 ? 4 * p * p * p : 1 - pow(2 - 2 * p, 3) / 2
            move?(e); paintArm()
            if p >= 1 { moves.removeFirst(); move = nil }
        }
        if rate == goal, moves.isEmpty { link?.isPaused = true }
    }
    private func target(_ ahead: Double) -> CGFloat {
        arm.angle(radius: playing && duration > 0 ? 0.95 - 0.5 * CGFloat(min(1, (now + ahead) / duration)) : 1.15)
    }
    private func paintArm() {
        if cam.own?.arm == false { armLayer.contents = nil; return }
        guard let p = painter, let (i, r) = arm.paint(angle: armA, raised: armH, px: p.px, scene: p.scene) else { return }
        armLayer.contents = i; armLayer.frame = CGRect(x: r.minX * p.k + p.origin.x, y: r.minY * p.k + p.origin.y, width: r.width * p.k, height: r.height * p.k)
    }
    /// Lifts, goes through the rest if the song changed, lands at the right point.
    private func swing(viaRest: Bool) {
        func glide(_ ms: Double, _ to: @escaping () -> CGFloat) -> (Double, () -> (CGFloat) -> Void) {
            (ms, { [weak self] in let a = self?.armA ?? 0, b = to(); return { self?.armA = a + (b - a) * $0 } })
        }
        move = nil
        moves = [(320, { [weak self] in let h = self?.armH ?? 0; return { self?.armH = h + (1 - h) * $0 } })]
        if viaRest { moves.append(glide(800) { [weak self] in self?.arm.angle(radius: 1.15) ?? 0 }) }
        moves.append(glide(1250) { [weak self] in self?.target(1700) ?? 0 })
        moves.append((420, { [weak self] in { self?.armH = 1 - $0 } }))
        wakeLink()
    }
    /// The arm moves ~1 px per second: only redraws when that would show on screen.
    private func creep() {
        guard moves.isEmpty, playing, visible, calm != .still, let p = painter else { return }
        let to = target(0); guard abs(to - armA) * cam.a * Arm.L * p.px > 0.5 else { return }
        armA = to; paintArm()
    }
    /// For test photos: skips the transitions.
    func settle() { moves = []; move = nil; armH = 0; armA = target(0); rate = goal; paintArm(); wake() }

    /// Everything stopped at the same point, to compare two photos.
    func freeze() { ramp(); goal = 0; rate = 0; spin.setAffineTransform(.identity); armA = arm.angle(radius: 0.7); paintArm(); bar.isHidden = true; for l in [glow, weather, spin] + shelf as [CALayer] { l.removeAllAnimations() } }

    // MARK: Light, leaves and rain

    private func breathe() {
        hoverCovers(); glow.removeAnimation(forKey: "breathe"); glow.opacity = 0.8
        guard !look.room.day, calm.rawValue < Calm.low.rawValue, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        let a = CAKeyframeAnimation(keyPath: "opacity"); a.values = [0.55, 1, 0.8, 0.55]; a.keyTimes = [0, 0.38, 0.62, 1]; a.duration = 7; a.repeatCount = .infinity
        a.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeInEaseOut), count: 3); a.isRemovedOnCompletion = false
        a.preferredFrameRateRange = CAFrameRateRange(minimum: 10, maximum: 30, preferred: 20)
        glow.add(a, forKey: "breathe")
    }
    /// Covers without a shelf rise and fall slightly, each at its own pace.
    private func hoverCovers() {
        for l in shelf + [ring, pill] { l.removeAnimation(forKey: "drift"); l.removeAnimation(forKey: "tilt") }
        guard cam.own?.float == true, !dozing, calm.rawValue < Calm.low.rawValue, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        for (i, l) in shelf.enumerated() { l.add(sway(i, "transform.translation.y", 7 * (painter?.k ?? 0), 0), forKey: "drift"); l.add(sway(i, "transform.rotation.z", 0.006, 0.3), forKey: "tilt") }
        if case .shelf(let i) = hot { ride(i) }
    }
    /// The outline and the tag follow the cover: time always counts from the same start.
    private func ride(_ i: Int?) {
        for l in [ring, pill] as [CALayer] {
            l.removeAnimation(forKey: "drift")
            if let i, shelf.indices.contains(i), shelf[i].animation(forKey: "drift") != nil { l.add(sway(i, "transform.translation.y", 7 * (painter?.k ?? 0), 0), forKey: "drift") }
        }
    }
    private func sway(_ i: Int, _ key: String, _ far: CGFloat, _ late: Double) -> CAAnimation {
        let a = CABasicAnimation(keyPath: key); a.fromValue = -far; a.toValue = far; a.isAdditive = true
        a.duration = [3.7, 4.3, 3.4, 4.6][i % 4]; a.autoreverses = true; a.repeatCount = .infinity; a.timingFunction = .init(name: .easeInEaseOut)
        a.beginTime = 1; a.timeOffset = Double(i) * 1.9 + late * a.duration; a.isRemovedOnCompletion = false
        a.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30); return a
    }
    private var blowing = "", pane: (IOSurface, String)?
    private var sky: String { taste.decor.air == "auto" ? look.air : taste.decor.air }
    /// The image is only opened in its scene.
    private func wind() {
        blow(); fall()
        let t = top.weather; t.removeAllAnimations()
        t.isHidden = weather.isHidden; t.contents = weather.contents; t.opacity = weather.opacity; t.anchorPoint = weather.anchorPoint; t.bounds = weather.bounds; t.position = weather.position
        for k in weather.animationKeys() ?? [] { if let a = weather.animation(forKey: k) { t.add(a, forKey: k) } }
    }
    /// Snow, dust and falling rain. In a photo with a window they stay outside, behind the lyrics and the covers.
    private func fall() {
        guard let p = painter else { return }
        let r = look.room, kind = sky == "chuva" && !r.pane ? "" : sky, id = cam.name + r.mask, t0 = CACurrentMediaTime(), out = r.pane && kind != "poeira"
        if !out || kind == "nada" { pane = nil } else if pane?.1 != id { pane = Air.glass(cam, r.mask).map { ($0, id) } }
        stage.insertSublayer(air, above: out ? plates : weather)
        air.set(kind, bounds.size, k: p.k, glass: pane.map { ($0.0, CGRect(x: p.origin.x, y: p.origin.y, width: cam.W * p.k, height: cam.H * p.k)) }, since: t0)
        top.air.set(out ? "" : kind, bounds.size, k: p.k, glass: nil, since: t0)
    }
    private func blow() {
        let file = sky == "folhas" ? "leaves" : sky == "chuva" && !look.room.pane ? "rain" : nil
        weather.removeAllAnimations()
        guard let file else { weather.isHidden = true; weather.contents = nil; blowing = ""; return }
        if blowing != file { weather.contents = photo(file).flatMap { decode($0, max: file == "leaves" ? 640 : 1024) }.flatMap { i in sheet(i.width, i.height) { $0.put(i, CGRect(x: 0, y: 0, width: i.width, height: i.height)) } }; blowing = file }
        weather.isHidden = false
        let v = max(bounds.width, bounds.height), still = calm.rawValue >= Calm.low.rawValue || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        func loop(_ key: String, _ from: CGFloat, _ to: CGFloat, _ d: Double) {
            let a = CABasicAnimation(keyPath: key); a.fromValue = from; a.toValue = to; a.duration = d; a.beginTime = CACurrentMediaTime(); a.autoreverses = true; a.repeatCount = .infinity
            a.timingFunction = .init(name: .easeInEaseOut); a.isRemovedOnCompletion = false; a.preferredFrameRateRange = CAFrameRateRange(minimum: 24, maximum: 60, preferred: 30)
            weather.add(a, forKey: key)
        }
        if file == "leaves" {
            weather.opacity = 0.5; weather.anchorPoint = CGPoint(x: 1, y: 0); weather.bounds = CGRect(x: 0, y: 0, width: 0.84 * v, height: 0.84 * v)
            weather.position = CGPoint(x: bounds.width + 0.06 * v, y: -0.06 * v)
            if !still { loop("transform.rotation.z", -1.3 * .pi / 180, 1.5 * .pi / 180, 11); loop("transform.scale", 1, 1.025, 11) }
        } else {
            weather.opacity = 0.24; weather.anchorPoint = CGPoint(x: 0.5, y: 0.5); weather.bounds = CGRect(x: 0, y: 0, width: 1.2 * v, height: 1.2 * v)
            weather.position = CGPoint(x: bounds.midX, y: bounds.midY)
            if !still { loop("transform.translation.y", -0.036 * v, 0.036 * v, 24) }
        }
    }

    // MARK: Commands

    private var vol = 50, volSent = -1, lastVol = 50, volHold = 0.0, volTimer: Timer?
    private func setVol(_ v: Int) {
        guard hasVolume else { return }
        vol = max(0, min(100, v)); if vol > 0 { lastVol = vol }
        volHold = clock + 2000; bar.show(volume: vol)
        guard volTimer == nil else { return }
        let t = Timer(timeInterval: 0.09, repeats: false) { [weak self] _ in
            guard let self else { return }
            volTimer = nil; if vol != volSent { volSent = vol; command("volume", vol) }
        }
        volTimer = t; RunLoop.main.add(t, forMode: .common)
    }
    private func seek(_ ms: Double) {
        guard canSeek else { return }
        let to = max(0, min(duration - 500, ms))
        setPos(to); holdUntil = clock + 1500; command("seek", Int(to)); bar.time(now, duration)
        if playing { swing(viaRest: false) }
    }
    private func toggle() {
        guard s["status"] as? String == "track" else { return command("open", nil) }
        if asleep { rouse(); return command("playpause", nil) }
        holdUntil = clock + 1500; setPlaying(!playing); command("playpause", nil)
    }
    private func press(_ cmd: String) {
        wake()
        let track = s["status"] as? String == "track"
        switch cmd {
        case "playpause": toggle()
        case "mute": setVol(vol > 0 ? 0 : (lastVol > 0 ? lastVol : 50))
        case "scenes": bar.pickScene(choice, album: album) { [weak self] in self?.command("scene", $0) }
        case "pin": pin(!pinned)
        case "queue": source = nil; if library?.tab == "fila", library?.inside == false { closeLibrary() } else { openLibrary("fila"); if account != nil { turn(to: "fila") } }
        case "search": source = nil; openLibrary(search: true)
        case "devices": if let p = bar.popover, p.isShown { p.close() } else { command("devices", nil) }
        case "screens": bar.pickScreen(displays) { [weak self] in self?.command("screen", $0) }
        case "shuffle", "repeat", "like":
            guard track, s["talk"] == nil, s["dj"] == nil || cmd == "like" else { return }
            if cmd == "shuffle", !hasShuffle { return }
            if cmd == "repeat", !hasRepeat { return }
            if cmd == "like", s["liked"] == nil { return }
            modeHold = clock + 2500
            if cmd == "shuffle" { let on = !(s["shuffle"] as? Bool ?? false); s["shuffle"] = on; command("shuffle", on ? "on" : "off") }
            if cmd == "repeat" {
                let next = ["off": "context", "context": s["liked"] == nil ? "off" : "track", "track": "off"][s["repeat"] as? String ?? "off"] ?? "off"
                s["repeat"] = next; command("repeat", next)
            }
            if cmd == "like" { s["liked"] = !(s["liked"] as? Bool ?? false); command("like", nil) }
            showModes()
        case "next": if canNext { command(cmd, nil) }
        case "previous": if canPrev { command(cmd, nil) }
        default: command(cmd, nil)
        }
    }

    func showDevices(_ l: [Outlet]) {
        guard !bar.isHidden, !bar.devices.isHidden, bar.popover?.isShown != true else { return }
        bar.pickDevice(l) { [weak self] in self?.command("transfer", $0) }
    }

    // MARK: Mouse and keyboard

    private enum Spot: Equatable { case sleeve, name(Int), shelf(Int), tag(Int), verse(Int), disc, bar, table }
    private var hot: Spot?, pressed: Spot?, entry: Double?, wheel: CGFloat = 0, quiet = true, rest: Timer?, clockTimer: Timer?, creepTimer: Timer?

    private func quad(_ q: [CGPoint]) -> CGPath {
        let p = CGMutablePath(); guard let t = painter else { return p }
        p.addLines(between: q.map { CGPoint(x: $0.x * t.k + t.origin.x, y: $0.y * t.k + t.origin.y) }); p.closeSubpath(); return p
    }
    private func spot(_ p: CGPoint) -> Spot {
        if !bar.isHidden && (bar.frame.contains(p) || news?.frame.contains(p) == true) || panel?.frame.contains(p) == true || library?.frame.contains(p) == true || edge.shown && edge.frame.contains(p) { return .bar }
        guard let t = painter, intro == nil, library == nil, panel == nil else { return .table } // with a panel open, clicking the room only closes it
        if let i = tagPart(p) { return .tag(i) }
        let l = cam.at(-1, 0).x, r = cam.at(1, 0).x, top = cam.at(0, -1).y, bot = cam.at(0, 1).y, u = (p.x - t.origin.x) / t.k, v = (p.y - t.origin.y) / t.k
        if pow((u - (l + r) / 2) / ((r - l) / 2), 2) + pow((v - (top + bot) / 2) / ((bot - top) / 2), 2) < 1 { return .disc }
        if quad(cam.sleeve).contains(p) { // on the cover only what is written leads somewhere; without music, the whole cover calls the app
            guard s["status"] as? String == "track" else { return .sleeve }
            return written.first { names.contains($0.id) && $0.rows.contains { $0.insetBy(dx: -4, dy: -1).contains(p) } }.map { .name($0.id) } ?? .table
        }
        for i in cam.shelf.indices where shelfItem.indices.contains(i) && shelfItem[i] != nil && quad(cam.shelf[i]).contains(p) { return .shelf(i) }
        if !verses.isEmpty, wall.frame.insetBy(dx: -12, dy: -12).contains(p), let i = wall.verse(at: CGPoint(x: p.x - wall.frame.minX, y: p.y - wall.frame.minY)) { return .verse(i) }
        return .table
    }

    /// The cover's text and where it is. Redone only when it changes.
    private var written: [(id: Int, rows: [CGRect], under: [CGFloat], thick: CGFloat)] {
        guard let p = painter else { return [] }
        let k = "\(card)\(p.k)\(p.origin)\(p.scale)\(cam.name)"; if k != writtenOf { writtenOf = k; writtenWas = p.words(on: cam.sleeve, card) }
        return writtenWas
    }
    private var writtenOf = "", writtenWas: [(id: Int, rows: [CGRect], under: [CGFloat], thick: CGFloat)] = []
    /// Which lines really belong to the song (and aren't a notice, like "Opening…").
    private var names: [Int] {
        if s["talk"] != nil { return [0] }
        return [0] + (card.artist == s["artist"] as? String ? [1] : []) + (card.album.isEmpty ? [] : [2])
    }
    private func hover(_ to: Spot?) {
        guard to != hot else { return }
        hot = to; if case .verse(let i) = to { wall.hot = i } else { wall.hot = nil }
        var text: String?, shape: [CGPoint] = [], tip: String?
        switch to {
        case .sleeve: text = tr("Abrir no %@", s["app"] as? String ?? "Spotifast") + "  ↗\u{FE0E}"; shape = cam.sleeve; if !taste.title { tip = "\(s["title"] ?? "") · \(s["artist"] ?? "")" }
        case .shelf(let i): text = "▶\u{FE0E}  " + (onLists ? (shelfItem[i]?["title"] as? String).map { $0.count > 24 ? $0.prefix(23) + "…" : $0 } ?? tr("Tocar") : tr("Tocar")); shape = cam.shelf[i]; tip = shelfItem[i].map { "\($0["album"] ?? "") · \($0["artist"] ?? "")" }
        case .name(let i): tip = tr("Abrir no %@", s["app"] as? String ?? "Spotifast")
            if let w = written.first(where: { $0.id == i }) { // just a line under the text
                let line = CGMutablePath(); for (r, y) in zip(w.rows, w.under) { line.move(to: CGPoint(x: r.minX, y: y)); line.addLine(to: CGPoint(x: r.maxX, y: y)) }
                CATransaction.begin(); CATransaction.setDisableActions(true); ring.path = line; ring.lineWidth = w.thick; ring.strokeColor = rgba(255, 246, 234, i == 0 ? 1 : i == 1 ? 0.9 : 0.75); CATransaction.commit()
            }
        case .verse: tip = s["dj"] != nil ? tr("É este verso? Clique pra acertar a letra") : nil
        default: break
        }
        if case .shelf(let i) = to { ride(i) } else if to != nil { ride(nil) }
        toolTip = tip; var named = false; if case .name = to { named = true }
        if let text, let p = painter {
            CATransaction.begin(); CATransaction.setDisableActions(true)
            let (pic, size) = chip(text, 13, 33, p.scale); pill.contents = pic
            let q = quad(shape), b = q.boundingBox
            pill.bounds = CGRect(origin: .zero, size: size); pill.position = CGPoint(x: b.midX.rounded(), y: (to == .sleeve ? b.minY + b.height * 0.24 : b.midY).rounded()) // above the title
            if shape == cam.sleeve, let front = cam.front { // the record stays in front
                var t = CGAffineTransform(a: p.k, b: 0, c: 0, d: p.k, tx: p.origin.x, ty: p.origin.y)
                ring.path = q.subtracting(front.copy(using: &t)!)
            } else { ring.path = q }
            ring.lineWidth = 2; ring.strokeColor = rgba(255, 226, 186, 0.85)
            CATransaction.commit()
        }
        for l in [ring, pill] as [CALayer] {
            let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = l.presentation()?.opacity ?? l.opacity; a.duration = 0.22
            l.opacity = text != nil || named && l === ring ? 1 : 0; l.add(a, forKey: "o")
        }
    }

    /// Pointing hand on everything clickable, in the room, the player and the panels.
    private func clickable(_ p: CGPoint) -> Bool? {
        if hot != nil, hot != .bar, hot != .table { return true }
        var v = superview.flatMap { hitTest($0.convert(p, from: self)) }
        if v is NSTextView || (v as? NSTextField)?.isEditable == true { return nil } // a text field has its own cursor
        while let x = v, x !== self { if let t = x as? Tappable { return t.tappable }; if let b = x as? NSButton { return b.isEnabled }; v = x.superview }
        return false
    }
    private func aim(_ p: CGPoint) {
        guard NSApp.isActive, !bar.moving, bar.popover?.isShown != true, let on = clickable(p) else { return }
        (on ? NSCursor.pointingHand : .arrow).set()
    }
    private func wake() {
        if demo { return }
        stir()
        if dozing || intro != nil || desk != nil { return }
        if quiet {
            placeBar(); quiet = false; bar.isHidden = false; bar.layoutSubtreeIfNeeded(); bar.time(now, duration)
            NSAnimationContext.runAnimationGroup { $0.duration = 0.3; bar.animator().alphaValue = 1; news?.isHidden = false; news?.animator().alphaValue = 1 }
            pace()
        }
        arm(2.4)
    }
    /// The bar's and the arm's clocks. With the music stopped, the arm's goes away and the bar's only watches the Dock.
    private func pace() {
        func every(_ d: Double, _ slack: Double, _ f: @escaping () -> Void) -> Timer { let t = Timer(timeInterval: d, repeats: true) { _ in f() }; t.tolerance = slack; RunLoop.main.add(t, forMode: .common); return t }
        clockTimer?.invalidate(); clockTimer = nil; creepTimer?.invalidate(); creepTimer = nil
        if playing { creepTimer = every(0.5, 0.15) { [weak self] in self?.creep() } }
        if !quiet { clockTimer = every(playing ? 0.2 : 1, playing ? 0.05 : 0.3) { [weak self] in guard let self else { return }; followDock(); if !bar.track.dragging { bar.time(now, duration) } } }
    }
    private func arm(_ after: Double) {
        rest?.invalidate()
        rest = Timer.scheduledTimer(withTimeInterval: after, repeats: false) { [weak self] _ in
            guard let self else { return }
            let over = window.map { let p = self.convert($0.mouseLocationOutsideOfEventStream, from: nil); return self.bar.frame.contains(p) || self.news?.frame.contains(p) == true } ?? false
            if pinned { return }
            if bar.moving || bar.track.dragging || bar.volume.dragging || bar.popover?.isShown == true || over { arm(1.5) } else { hush() }
        }
    }
    private func hush(_ force: Bool = false) {
        guard !quiet, force || !pinned else { return }
        quiet = true; rest?.invalidate(); clockTimer?.invalidate(); clockTimer = nil; bar.hover(nil)
        NSAnimationContext.runAnimationGroup({ $0.duration = 0.4; bar.animator().alphaValue = 0; news?.animator().alphaValue = 0 }, completionHandler: { [weak self] in if let self, quiet { bar.isHidden = true; news?.isHidden = true } })
        if full, window?.isKeyWindow == true, hot != nil { NSCursor.setHiddenUntilMouseMoves(true) }
    }

    /// With the window out of focus the bar appears and responds; highlighting covers only works with focus, like clicking them.
    private var locked: Spot?, lockedAt = 0.0
    /// A picker closed: what ended up under the mouse only counts again after the mouse leaves it.
    private func lockSpot() {
        guard let w = window else { return }
        let at = spot(convert(w.mouseLocationOutsideOfEventStream, from: nil)); lockedAt = clock
        locked = at == .table || at == .bar ? nil : at; hover(nil); showTag(inside)
    }
    /// The mouse really is over the room, and not over another window in front of it.
    private var inside: Bool { guard let w = window, w.isVisible, !w.ignoresMouseEvents else { return false }; return w.frame.contains(NSEvent.mouseLocation) && NSWindow.windowNumber(at: NSEvent.mouseLocation, belowWindowWithWindowNumber: 0) == w.windowNumber }
    private func pointer(_ e: NSEvent) {
        if demo { return }
        let p = convert(e.locationInWindow, from: nil), at = spot(p); defer { aim(p); feel(p) }
        if locked != nil, bar.popover?.isShown != true { if at == locked { wake(); bar.hover(nil); showTag(true); return }; locked = nil }
        wake(); bar.hover(at == .bar ? bar.convert(p, from: self) : nil)
        let live = window?.isKeyWindow == true && bar.popover?.isShown != true
        hover(live ? at : nil)
        if case .tag(let i) = at { showTag(true, hot: live ? i : -1) } else { showTag(true) } // with the mouse in the room, always at hand
    }
    override func mouseEntered(with e: NSEvent) { pointer(e) }
    override func mouseMoved(with e: NSEvent) { pointer(e) }
    override func mouseExited(with e: NSEvent) {
        locked = nil; hover(nil); showTag(false); if glimpse { drift() }; if !bar.moving, !bar.track.dragging, !bar.volume.dragging, bar.popover?.isShown != true { hush() }
    }
    func focused(_ on: Bool) { if !on { hover(nil) }; showTag(inside) }

    /// Only called on the click that brings the window forward: that click triggers neither cover nor record.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { entry = event?.timestamp; return true }
    override func mouseDown(with e: NSEvent) {
        let at = spot(convert(e.locationInWindow, from: nil))
        if panel != nil { pressed = nil; entry = nil; return closePanel() }
        let entering = entry == e.timestamp || dozing || bar.popover?.isShown == true || at == locked || clock - lockedAt < 300; entry = nil; stir() // the click that wakes it triggers nothing
        pressed = entering ? nil : at
        if at == .table {
            if library != nil, !entering { closeLibrary() } else if e.clickCount == 2, !entering { command("toggleFull", nil) } else if !full { window?.performDrag(with: e) }
        }
    }
    override func mouseUp(with e: NSEvent) {
        defer { pressed = nil }
        guard let p = pressed, p == spot(convert(e.locationInWindow, from: nil)) else { return }
        switch p {
        case .disc: toggle()
        case .sleeve: command("open", nil)
        case .name(let i): command("page", i)
        case .tag(let i): pressTag(i)
        case .verse(let i): if let t = wall.time(i) { if s["dj"] != nil { lag = t - now; sing() } else { seek(t); if !playing { toggle() } } }
        case .shelf(let i):
            guard let r = shelfItem[i] else { return }
            rouse(); command("pick", r)
        default: break
        }
    }
    override func scrollWheel(with e: NSEvent) {
        if intro != nil || [panel, library].contains(where: { ($0 as NSView?)?.frame.contains(convert(e.locationInWindow, from: nil)) == true }) { return }
        wake()
        if onLists, shelfZone.contains(convert(e.locationInWindow, from: nil)) { return rollShelf(e) }
        wheel += -e.scrollingDeltaY * (e.hasPreciseScrollingDeltas ? 1 : 40) * (e.isDirectionInvertedFromDevice ? 1 : -1)
        if abs(wheel) >= 4 { setVol(vol + Int(wheel / 4)); wheel = wheel.truncatingRemainder(dividingBy: 4) }
    }
    override func keyDown(with e: NSEvent) {
        guard e.modifierFlags.intersection([.command, .control]).isEmpty else { return super.keyDown(with: e) }
        let k = e.specialKey
        if intro == nil, k == .upArrow || k == .downArrow { wake(); return setVol(vol + (k == .upArrow ? 5 : -5)) }
        if e.isARepeat { return }
        if intro != nil { if e.charactersIgnoringModifiers == "\u{1B}" { command("skip", nil) }; return }
        switch (k, e.charactersIgnoringModifiers?.lowercased()) {
        case (.rightArrow?, _): press("next")
        case (.leftArrow?, _): press("previous")
        case (_, " "): press("playpause")
        case (_, "f"): command("toggleFull", nil)
        case (_, "m"): command("nextScreen", nil)
        case (_, "s"): press("shuffle")
        case (_, "r"): press("repeat")
        case (_, "l"): if s["liked"] != nil { press("like") }
        case (_, "\u{1B}"): if panel != nil { closePanel() } else if let library { if !library.back() { closeLibrary() } } else if full { command("toggleFull", nil) }
        default: super.keyDown(with: e)
        }
    }
}
