import AppKit
import UniformTypeIdentifiers

// MARK: - Theme editor: the real room on the left, with the markers on top, and one step at a time on the right

final class Studio: NSObject, NSWindowDelegate, NSTextFieldDelegate, NSTextViewDelegate {
    static var open: Studio?
    static let draft = "rascunho"
    /// Tests use another pasteboard, so the person's own isn't wiped.
    static let board = ProcessInfo.processInfo.environment["DISCKO_BOARD"].map { NSPasteboard(name: .init($0)) } ?? .general
    /// Saved and wants to use it: the app switches the room's theme.
    static var use: (String) -> Void = { _ in }

    let win: NSWindow, stage = SceneView(frame: CGRect(x: 0, y: 0, width: 800, height: 450))
    private let marks = Marks(), floor = Floor(), side = NSScrollView(), page = Floor(), hello = Hello(), toast = Toast()
    var pack: Pack, tall = false
    /// See the room in another screen's shape: the whole photo, a MacBook or a monitor. The pieces only have handles on the photo.
    private lazy var looks = Slide(["Foto", "MacBook", "Monitor"].map { tr($0) }, 264) { [weak self] in self?.look($0) }
    private var view = 0
    func look(_ n: Int) {
        view = n; looks.go(n); marks.isHidden = now == nil || n > 0; if !Studio.still { let f = CATransition(); f.type = .fade; f.duration = 0.3; floor.layer?.add(f, forKey: "tela") }; place()
    }
    var part = Part.record { didSet { if view > 0 { look(0) }; if part != oldValue { drawing = nil; marks.pick = nil; marks.stir(); fill() } } }
    /// Images not yet written to disk.
    private var fresh: [String: Data] = [:], order = Order(), dirty = false, more = false, copied = Set<Int>(), watch: Watch?, looked = ""
    /// The perspective is still the one the app worked out: it follows the outline.
    private var guessed = Set<Bool>()
    fileprivate(set) var step = 0
    /// Points of the outline being drawn.
    var drawing: [CGPoint]?
    private var past: [Pack] = [], future: [Pack] = []

    /// With no theme, starts from scratch.
    static func show(_ p: Pack? = nil) {
        if let s = open { if p == nil || !s.leave() { return s.win.makeKeyAndOrderFront(nil) } else { s.win.close() } }
        let s = Studio(p ?? Pack()); open = s; s.win.center(); s.win.makeKeyAndOrderFront(nil); NSApp.activate(ignoringOtherApps: true)
    }
    init(_ p: Pack) {
        pack = p
        if p.stock, let u = p.home { // one of the app's themes becomes the start of another, the person's own
            for n in p.images { fresh[n] = try? Data(contentsOf: u.appendingPathComponent(n)) }; pack.id = ""; pack.name = ""; pack.author = ""; pack.license = ""; pack.home = nil; pack.stock = false
        }
        if pack.id.isEmpty { pack.id = Studio.draft }
        win = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 1240, height: 760), styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        super.init()
        win.title = tr("Editor de temas"); win.isReleasedWhenClosed = false; win.delegate = self; win.minSize = CGSize(width: 900, height: 560); win.appearance = NSAppearance(named: .darkAqua); win.titlebarAppearsTransparent = true; win.backgroundColor = NSColor(srgbRed: 0.09, green: 0.08, blue: 0.075, alpha: 1)
        let root = Floor(); win.contentView = root; root.act = { [weak self] in self?.place() }
        stage.demo = true; marks.studio = self; floor.addSubview(stage); floor.addSubview(marks); floor.addSubview(looks); looks.go(0); floor.wantsLayer = true; floor.addSubview(hello); hello.pick = { [weak self] in self?.choose() }
        side.documentView = page; side.drawsBackground = false; side.hasVerticalScroller = false; side.automaticallyAdjustsContentInsets = false
        for v in [floor, side, toast] as [NSView] { root.addSubview(v) }
        root.keys = { [weak self] e in self?.key(e) ?? false }
        floor.drop = { [weak self] in self?.take($0) }; floor.registerForDraggedTypes([.fileURL, .png, .tiff, Floor.jpeg])
        tall = pack.wide == nil && pack.tall != nil; load(); follow(); step = pack.wide == nil && pack.tall == nil ? 0 : 1; place(); fill(); stageUp(keep: false)
        stage.update(["status": "track", "playing": true, "key": "editor", "title": tr("Nome da música"), "artist": tr("Artista"), "album": tr("Álbum"), "duration": 3_600_000, "position": 1_200_000, "art": "amostra:0", "app": ""])
        stage.setShelf((1...8).map { ["title": "\($0)", "artist": "", "album": "\($0)", "art": "amostra:\($0)", "uri": ""] }); stage.sample(Craft.lyrics)
    }

    // MARK: Open theme

    var now: Layout? { get { tall ? pack.tall : pack.wide } set { if tall { pack.tall = newValue } else { pack.wide = newValue } } }
    private func load() { pack.pics = [:]; for l in [pack.wide, pack.tall].compactMap({ $0 }) { if let d = fresh[l.image], let s = CGImageSourceCreateWithData(d as CFData, nil) { pack.pics[l.image] = decode(s, max: 3840) } else if let u = pack.home { pack.pics[l.image] = Picture.open(u.appendingPathComponent(l.image)) } } }
    /// The folder changed from outside: another photo saved over it, or theme.json edited by hand. Whatever the person is editing here stays.
    private func follow() {
        looked = pack.mark
        watch = pack.home.map { u in Watch(u) { [weak self] in
            guard let self else { return }
            do {
                let p = try Pack(folder: u); guard p.mark != looked else { return }
                if dirty { pack.mark = p.mark } else { let id = pack.id; pack = p; pack.id = id }
                looked = p.mark; load(); say(tr("A pasta do tema mudou. Já estou mostrando a versão nova.")); fill(); stageUp(keep: false)
            } catch { say(error.localizedDescription, bad: true) }
        } }
    }
    /// Takes the theme to the editor's room. `keep`: only the pieces moved.
    private var waiting: Bool?
    func stageUp(keep: Bool) {
        marks.stir(); if waiting != nil { waiting = waiting! && keep; return }
        waiting = keep
        DispatchQueue.main.async { [weak self] in
            guard let self, let keep = waiting else { return }; waiting = nil; draw(keep: keep)
        }
    }
    private func draw(keep: Bool) {
        let none = now == nil || pack.pics[now!.image] == nil; if !keep, !none, !Studio.still { let f = CATransition(); f.type = .fade; f.duration = 0.35; stage.layer?.add(f, forKey: "troca") }; stage.isHidden = none; marks.isHidden = none || view > 0; hello.isHidden = !none; guard !none else { return }
        var p = pack; p.id = Studio.draft; Craft.draft = Theme(p)
        stage.configure(scene: "tema:" + Studio.draft, choice: "", crackle: false, full: true, displays: []); stage.refresh(keep: keep)
    }
    /// A change that can be undone.
    func change(keep: Bool = true, refill: Bool = false, _ f: (Studio) -> Void) { remember(); f(self); dirty = true; win.isDocumentEdited = true; if refill { fill() }; stageUp(keep: keep) }
    /// The color picker sends dozens of colors a second: they count as a single change.
    private var tinted = 0.0
    private func tint(_ f: (inout Pack) -> Void) { let t = CACurrentMediaTime(); if t - tinted > 1 { remember() }; tinted = t; f(&pack); dirty = true; win.isDocumentEdited = true; stageUp(keep: true) }
    func remember() { past.append(pack); if past.count > 80 { past.removeFirst() }; future = [] }
    /// A click that changed nothing doesn't use up an undo.
    func forget() { if let p = past.last, p.wide == pack.wide, p.tall == pack.tall { past.removeLast() } }
    func undo(_ back: Bool) {
        guard let p = back ? past.popLast() : future.popLast() else { return }
        if back { future.append(pack) } else { past.append(pack) }
        for (n, i) in p.pics where pack.pics[n] !== i { fresh[n] = try? Picture.jpeg(i) } // the photo comes back along with the pieces
        pack = p; dirty = true; if now == nil { tall.toggle() }; marks.pick = nil; drawing = nil; place(); fill(); stageUp(keep: false)
    }
    /// A piece moved on the markers: only counts if the theme is still valid.
    func edit(_ l: Layout, record: Bool = false, pin: Bool = false) {
        var l = l; if record { l.disc.pin = nil; if pin { guessed.remove(tall) } }
        if record || part == .cover { l.crop() }
        guard l.sane else { return }; now = l; dirty = true; win.isDocumentEdited = true; stageUp(keep: true)
    }
    func disc(_ o: Oval, from d: Disc, k: CGFloat? = nil) -> Disc { Disc(o, k: k ?? (guessed.contains(tall) ? nil : d.k), in: now!.size, painted: d.painted) }

    // MARK: Photos

    func take(_ d: Data) {
        do {
            let j = try Picture.bring(d); guard let s = CGImageSourceCreateWithData(j as CFData, nil), let z = Picture.size(s), let i = decode(s, max: 3840) else { throw Flaw("Não consegui abrir essa imagem.") }
            guard max(z.width, z.height) / min(z.width, z.height) <= 3.5 else { throw Flaw("Essa foto é comprida demais. Use uma de até três vezes e meia.") }
            remember(); tall = z.height > z.width; let name = tall ? "tall.jpg" : "wide.jpg"; fresh[name] = j; pack.pics[name] = i
            let old = now, start = Layout.fresh(z); var l = start; let seen = l.read(i)
            if let c = seen?.image { fresh[name] = try Picture.jpeg(c); pack.pics[name] = c } // the colors have done their job: the photo stays clean
            var o0 = old; if let h = old?.H, !tall, abs(h - Layout.screen) < 3, z.height / z.width < 0.6 { let was = 2720 * z.height / z.width; o0?.shift(((was - h) * Layout.above).rounded()); o0?.H = was } // the previous one had already been extended
            if seen == nil, var o = o0, abs(o.H / o.W / (z.height / z.width) - 1) < 0.015 { o.image = name; now = o; say(tr("Foto trocada.")) } // another attempt at the same scene
            else {
                if !l.sane { l = start; l.disc.painted = true; l.post = true; l.blank = false; l.shelfBlank = false }
                now = l; if seen?.record == nil { guessed.insert(tall) }; if pack.wide == nil || pack.tall == nil { dress(pack.pics[name] ?? i) }
                marks.glide(from: start); say(seen != nil ? tr("Tudo no lugar.") : l.disc.painted ? tr("Sem toca-discos na foto: o app pinta um.") : tr("Encaixei o que achei. Confira."))
            }
            if let (l, c) = now.flatMap({ l in pack.pics[name].flatMap { l.whole($0) } }) { fresh[name] = try Picture.jpeg(c); pack.pics[name] = c; now = l }
            pack.source = pack.source.isEmpty ? "ai" : pack.source; dirty = true; win.isDocumentEdited = true; step = 1; place(); fill(); stageUp(keep: false)
        } catch { say(error.localizedDescription, bad: true) }
    }
    /// An old theme with a 16:9 photo: extends it at the top and bottom.
    func whole() {
        guard let l = now, let (n, c) = pack.pics[l.image].flatMap({ l.whole($0) }), let j = try? Picture.jpeg(c) else { return }
        change(keep: false, refill: true) { s in var n = n; n.image = "wide.jpg"; s.fresh["wide.jpg"] = j; s.pack.pics["wide.jpg"] = c; s.now = n; s.place() }
    }
    /// The colors and the time of day come from the photo itself.
    private func dress(_ i: CGImage) {
        let p = Palette(cover: i); func n(_ c: NSColor) -> Int { let c = c.usingColorSpace(.sRGB)!; return Int(c.redComponent * 255) << 16 | Int(c.greenComponent * 255) << 8 | Int(c.blueComponent * 255) }
        pack.swatch = [n(p.light), n(p.room)]
        if let s = bitmap(8, 8, { $0.put(i, CGRect(x: 0, y: 0, width: 8, height: 8)) }), let d = s.dataProvider?.data as Data? { pack.mood = d.enumerated().reduce(0) { $1.offset % 4 == 3 ? $0 : $0 + Int($1.element) } / 192 > 128 ? "day" : "night" }
    }
    private func choose() {
        let o = NSOpenPanel(); o.allowedContentTypes = [.image]; o.beginSheetModal(for: win) { [weak self] r in if r == .OK, let u = o.url, let d = try? Data(contentsOf: u) { self?.take(d) } }
    }
    /// ⌘V: a photo copied from anywhere goes straight in, without becoming a file first.
    @discardableResult private func paste() -> Bool { guard let d = Floor.grab(Studio.board) else { return false }; take(d); return true }
    private func key(_ e: NSEvent) -> Bool {
        guard e.modifierFlags.contains(.command) else { return false }; let typing = win.firstResponder is NSTextView
        switch e.charactersIgnoringModifiers?.lowercased() {
        case "v": if paste() { return true }; if typing { return false }; say(tr("Copie uma imagem primeiro."), bad: true); return true
        case "z" where !typing: undo(!e.modifierFlags.contains(.shift)); return true
        case "s": save(use: false); return true
        default: return false
        }
    }
    private func start(from t: Theme) {
        remember(); let id = pack.id, name = pack.name; pack = Pack(scene: t, id: id); pack.name = name; pack.author = ""; pack.license = ""; pack.home = nil
        for n in pack.images { fresh[n] = try? Pack.stock(t)(n) }; load(); guessed = []; tall = false; dirty = true; step = 1; place(); fill(); stageUp(keep: false)
    }

    // MARK: Save

    private func bytes(_ n: String) throws -> Data {
        if let d = fresh[n] { return d }
        guard let u = pack.home, let d = try Pack.slurp(u.appendingPathComponent(n), Zip.each, n) else { throw Flaw("Falta a imagem “%@”.", n) }; return d
    }
    /// The theme as it will ship, already read back under the same rules as whoever installs it.
    private func ready() throws -> Pack {
        win.makeFirstResponder(nil)
        var p = pack; guard p.wide != nil || p.tall != nil else { throw Flaw("Escolha uma foto primeiro.") }
        p.name = p.name.trimmingCharacters(in: .whitespaces); guard !p.name.isEmpty else { step = 2; fill(); (kept["c:Nome do tema"] as? Field)?.ask(); throw Flaw("Dê um nome ao tema.") }
        if p.id == Studio.draft { p.id = Craft.id(for: p.name) }; p.wide = p.wide?.tidy; p.tall = p.tall?.tidy
        _ = try Pack(zip: Zip(Zip.pack(p.bundle(bytes)))); return p
    }
    @discardableResult func save(use: Bool) -> Bool {
        do {
            let p = try ready(); var out = p
            if let u = pack.home, u.deletingLastPathComponent().standardizedFileURL != Craft.home.standardizedFileURL { // the person's working folder: only write what belongs to the theme
                for (n, d) in try p.bundle(bytes) where n == Pack.file || fresh[n] != nil { try d.write(to: u.appendingPathComponent(n), options: .atomic) }
                out = try Pack(folder: u); if use { try Craft.install(u) }
            } else { out = try Craft.save(p, bytes) }
            let pics = pack.pics; pack = out; pack.pics = pics; fresh = [:]; dirty = false; win.isDocumentEdited = false; follow(); fill()
            say(tr("Tema salvo.")); if use { Studio.use("tema:" + out.id) }; return true
        } catch { say(error.localizedDescription, bad: true); return false }
    }
    /// A photo that came with the app isn't exported: the other side already has it. The button only exists when every photo is the person's.
    var shares: Bool { now != nil && !pack.images.contains { n in (try? bytes(n)).map(Craft.ours) ?? true } }
    func export() {
        do {
            let p = try ready(), s = NSSavePanel(); s.nameFieldStringValue = p.id + "." + Pack.ext; if let t = UTType(filenameExtension: Pack.ext) { s.allowedContentTypes = [t] }
            s.beginSheetModal(for: win) { [weak self] r in guard let self, r == .OK, let u = s.url else { return }; do { try Craft.export(p, to: u, bytes); say(tr("Exportado.")) } catch { say(error.localizedDescription, bad: true) } }
        } catch { say(error.localizedDescription, bad: true) }
    }
    /// May we leave? Asks when something is unsaved.
    func leave() -> Bool {
        guard dirty else { return true }
        let a = NSAlert(); a.messageText = tr("Salvar o tema antes de fechar?"); for t in ["Salvar", "Cancelar", "Não salvar"] { a.addButton(withTitle: tr(t)) }
        switch a.runModal() { case .alertFirstButtonReturn: return save(use: false); case .alertThirdButtonReturn: dirty = false; return true; default: return false }
    }
    func windowShouldClose(_ w: NSWindow) -> Bool { leave() }
    func windowWillClose(_ n: Notification) { watch = nil; Craft.draft = nil; win.contentView = nil; Studio.open = nil }

    // MARK: Window

    static var still: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    private func say(_ t: String, bad: Bool = false) { toast.show(t, bad: bad, in: speech) }
    /// Where notices appear: above the screen picker.
    private var speech: CGRect { var r = floor.frame; if now != nil, !tall { r.size.height -= 44 }; return r }
    private static let width: CGFloat = 324
    private func place() {
        guard let root = win.contentView else { return }
        let b = root.bounds, w = Studio.width, m: CGFloat = 18
        side.frame = CGRect(x: b.maxX - w, y: 32, width: w, height: b.height - 32)
        floor.frame = CGRect(x: m, y: 32, width: b.width - w - m, height: b.height - 32 - m); var f = floor.bounds
        hello.frame = f; looks.isHidden = now == nil || tall; if tall, view > 0 { view = 0; looks.go(0); marks.isHidden = false }
        looks.frame.origin = CGPoint(x: ((f.width - looks.frame.width) / 2).rounded(), y: floor.isFlipped ? f.height - 34 : 0); if !looks.isHidden { f.size.height -= 48; if !floor.isFlipped { f.origin.y = 48 } }
        floor.dashed = now == nil; toast.seat(in: speech)
        guard let l = now else { return }
        let z = view == 0 ? l.size : view == 1 ? CGSize(width: 1512, height: 982) : CGSize(width: 1920, height: 1080), k = min(f.width / z.width, f.height / z.height)
        let r = CGRect(x: f.minX + ((f.width - z.width * k) / 2).rounded(), y: f.minY + ((f.height - z.height * k) / 2).rounded(), width: (z.width * k).rounded(), height: (z.height * k).rounded())
        if stage.frame != r { stage.frame = r; marks.frame = r; stage.needsLayout = true; marks.needsDisplay = true }
    }

    // MARK: Panel

    func go(_ n: Int) { guard n != step else { return }; step = n; side.contentView.scroll(to: .zero); fill(); marks.stir() }
    /// Pieces that survive the panel being rebuilt: this is what lets each one slide to its new place instead of blinking.
    private var kept: [String: NSView] = [:]
    private func keep<T: NSView>(_ id: String, _ make: () -> T) -> T { if let v = kept[id] as? T { return v }; let v = make(); v.identifier = .init(id); kept[id] = v; return v }

    func fill() {
        let at = side.contentView.bounds.origin, w = Studio.width, m: CGFloat = 20, cw = w - 2 * m
        var was: [String: CGRect] = [:]; for v in page.subviews { if let n = v.identifier?.rawValue { was[n] = v.frame } }; let first = page.subviews.isEmpty
        page.subviews.forEach { $0.removeFromSuperview() }
        var y: CGFloat = 6, order = 0, inputs: [NSTextField] = []
        defer { for (i, f) in inputs.enumerated() { f.nextKeyView = inputs[(i + 1) % inputs.count] } } // Tab moves from one field to the next
        /// `id` says which piece it is: the same one slides, a new one appears.
        func set(_ v: NSView, _ id: String, _ p: CGPoint) {
            v.identifier = .init(id); v.wantsLayer = true; v.frame.origin = p; page.addSubview(v); guard !first, !Studio.still, let l = v.layer else { return }
            if let o = was[id] { if o.origin != p { spring(l, "transform.translation.y", o.minY - p.y, 0, stiff: 260, damp: 28); if o.minX != p.x { spring(l, "transform.translation.x", o.minX - p.x, 0, stiff: 260, damp: 28) } } }
            else {
                let t = min(6, Double(order)) * 0.018, a = CABasicAnimation(keyPath: "opacity"); a.fromValue = 0; a.duration = 0.22; a.beginTime = CACurrentMediaTime() + t; a.fillMode = .backwards; l.add(a, forKey: "in"); spring(l, "transform.translation.y", 10, 0, stiff: 260, damp: 26, delay: t); order += 1
            }
        }
        func add(_ v: NSView, _ id: String, _ gap: CGFloat = 12) { set(v, id, CGPoint(x: m, y: y)); y = v.frame.maxY + gap }
        func text(_ t: String, _ size: CGFloat = 12, _ a: CGFloat = 0.5, _ gap: CGFloat = 14, _ weight: NSFont.Weight = .regular) { add(words(tr(t), size, weight, a, wrap: cw), "t:" + t, gap) }
        /// Name on the left, control on the right.
        func row(_ t: String, _ v: NSView, _ id: String, _ gap: CGFloat = 12) {
            let l = words(tr(t), 13, .medium, 0.88), h = max(28, v.frame.height); set(l, "r:" + t, CGPoint(x: m, y: y + ((h - l.frame.height) / 2).rounded())); set(v, id, CGPoint(x: m + cw - v.frame.width, y: y + ((h - v.frame.height) / 2).rounded())); y += h + gap
        }
        func flip(_ t: String, _ on: Bool, _ act: @escaping (Bool) -> Void) { let v = keep("f:\(tall)" + t) { Toggle(t, on, act) }; v.set(on); row(t, v, "f:" + t) }
        func slide(_ id: String, _ l: [String], _ on: Int, _ gap: CGFloat = 14, _ act: @escaping (Int) -> Void) { let v = keep(id) { Slide(l.map { tr($0) }, cw, act) }; v.go(on); add(v, id, gap) }
        func buttons(_ l: [(String, GlassButton)], _ gap: CGFloat = 14) { var x = m, h: CGFloat = 0; for (id, v) in l { set(v, id, CGPoint(x: x, y: y)); x = v.frame.maxX + 8; h = max(h, v.frame.height) }; y += h + gap }
        func field(_ hint: String, _ v: String, _ tag: Int) { let f = keep("c:" + hint) { Field(tr(hint), cw, tag, self) }; f.text = v; add(f, "c:" + hint, 8); inputs.append(f.f) }
        func menu(_ id: String, _ l: [(String, String)], _ on: String, _ act: @escaping (String) -> Void) { add(Pick(l.map { (tr($0.0), $0.1) }, on, cw, act), id, 8) }
        func count(_ n: Int, _ act: @escaping (Int) -> Void) -> Step { let v = keep("step\(step)") { Step(act) }; v.show(n); return v }

        slide("passos", ["Foto", "Peças", "Salvar"], step, 20) { [weak self] in self?.go($0) }
        if step == 1, pack.wide != nil, pack.tall != nil { slide("formato", ["Deitada", "Em pé"], tall ? 1 : 0, 16) { [weak self] in self?.turn($0 == 1) } }
        switch step {
        case 0:
            var x = m
            if now != nil { for t in [false, true] {
                let v = keep("foto\(t)") { Slot(t) { [weak self] in guard let self else { return }; if (t ? pack.tall : pack.wide) == nil { choose() } else { turn(t) } } }
                v.show((t ? pack.tall : pack.wide).flatMap { pack.pics[$0.image] }, on: now != nil && tall == t); set(v, "foto\(t)", CGPoint(x: x, y: y)); x = v.frame.maxX + 12
            }
            y += 128
            buttons([("colar", keep("colar") { GlassButton("Colar foto  ⌘V", icon: "doc.on.clipboard", main: true, size: 12.5) { [weak self] in guard let self else { return }; if !paste() { say(tr("Copie uma imagem primeiro."), bad: true) } } }), ("arquivo", keep("arquivo") { GlassButton("Arquivo", size: 12.5) { [weak self] in self?.choose() } })], now?.short == true ? 10 : 28)
                if now?.short == true { buttons([("inteira", keep("inteira") { GlassButton("Mostrar a foto inteira", icon: "arrow.up.and.down", size: 12.5) { [weak self] in self?.whole() } })], 4); text("Sua foto é mais larga que a tela do MacBook. O app completa em cima e embaixo.", 11.5, 0.5, 28) } }
            text("Criar com IA", 17, 0.95, 10, .semibold)
            let a = keep("ideia") { Idea(cw, self) }; a.view.string = self.order.idea; add(a, "ideia", 10)
            slide("ordem", ["Deitada", "Em pé"], self.order.tall ? 1 : 0, 10) { [weak self] in guard let self else { return }; self.order.tall = $0 == 1; self.order.count = $0 == 1 ? min(3, self.order.count) : max(4, self.order.count); copied = []; fill() }
            row("Capas na prateleira", count(self.order.count) { [weak self] in guard let self else { return }; self.order.count = min(8, max(0, self.order.count + $0)); copied = []; fill() }, "quantas", 14)
            for (n, t) in ["Copiar pedido", "Copiar molde"].enumerated() { let v = keep("passo\(n)") { Beat(n + 1, t, cw) { [weak self] in self?.hand(n) } }; v.done = copied.contains(n); add(v, "passo\(n)", 6) }
            y += 6; text("Cole os dois na sua IA e traga a foto com ⌘V. As capas saem rosa de propósito: a cor mostra ao app onde fica cada peça.", 11.5, 0.5, 24)
            menu("cenas", [("Partir de uma cena do Discko", "")] + ["manha", "noite", "chuva"].map { (Theme.of($0).title, $0) }, "") { [weak self] in if !$0.isEmpty { self?.start(from: Theme.of($0)) } }
        case 1:
            guard let l = now else { text("Escolha uma foto primeiro.", 13, 0.6); break }
            let d = keep("pecas") { Dock(cw) { [weak self] in self?.part = $0 } }; d.show(part, off: Set(Part.allCases.filter { $0 != .front && !has($0, l) })); add(d, "pecas", 18)
            let on = has(part, l), head = words(tr(part.title), 20, .semibold, 0.96); set(head, "nome:" + part.rawValue, CGPoint(x: m, y: y))
            if !part.needed, part != .front { let p = part, v = keep("liga:\(p.rawValue)\(tall)") { Toggle(p.title, on) { [weak self] in self?.put(p, $0) } }; v.set(on); set(v, "liga:" + p.rawValue, CGPoint(x: m + cw - 46, y: y)) }
            y += head.frame.height + 4; text(part.help, 12.5, 0.55, 18); guard on || part == .front else { break }
            var fit = false
            switch part {
            case .light:
                row("Cor", keep("cor:luz") { Dots([nil, 0xffd9a0, 0xff7a4a, 0xff8ac4, 0xb79cff, 0x7cc7ff], "Cor da luz") { [weak self] c in guard let self else { return }; tint { $0.light = c } } }.show(pack.light), "cor:luz", 16)
                let moods = ["day", "night", "rain"], air = ["none", "leaves", "rain"]
                slide("clima", ["Dia", "Noite", "Chuva"], moods.firstIndex(of: pack.mood) ?? 1, 10) { [weak self] i in self?.change(keep: false) { $0.pack.mood = moods[i] } }
                slide("ar", ["Parado", "Folhas", "Gotas"], air.firstIndex(of: pack.weather) ?? 0) { [weak self] i in self?.change { $0.pack.weather = air[i] } }
            case .record: slide("vinil", ["Vinil da foto", "Vinil do app"], l.disc.painted ? 1 : 0) { [weak self] i in self?.change(refill: true) { $0.now?.disc.painted = i == 1 } }; fit = !l.disc.painted
            case .arm: slide("base", ["Base da foto", "Base do app"], l.post ? 1 : 0) { [weak self] i in self?.change { $0.now?.post = i == 1 } }
            case .cover: flip("Luz da foto na capa", l.blank) { [weak self] v in self?.change(keep: false, refill: true) { $0.now?.blank = v } }; fit = l.blank
            case .shelf:
                row("Capas", count(l.shelf.count) { [weak self] in self?.count($0) }, "quantas")
                flip("Flutuar de leve", l.float) { [weak self] v in self?.change(keep: false) { $0.now?.float = v } }
                flip("Luz da foto nas capas", l.shelfBlank) { [weak self] v in self?.change(keep: false, refill: true) { $0.now?.shelfBlank = v } }; fit = l.shelfBlank
            case .lyrics: row("Cor", keep("cor:letra") { Dots([nil, 0xffffff, 0xffc46b, 0xff9ecb, 0x9fd8ff, 0x231a14], "Cor da letra") { [weak self] c in guard let self else { return }; tint { $0.ink = c } } }.show(pack.ink), "cor:letra", 16)
            case .front: buttons([(drawing == nil ? "contornar" : "parar", GlassButton(drawing == nil ? "Desenhar contorno" : "Cancelar", icon: drawing == nil ? "scribble" : "xmark", size: 12) { [weak self] in guard let self else { return }; drawing = drawing == nil ? [] : nil; marks.needsDisplay = true; fill() })] + (l.front.isEmpty ? [] : [("apagar", GlassButton("Apagar", size: 12) { [weak self] in self?.change(refill: true) { $0.now?.front = [] } })]))
            }
            let p = part
            y += 4; buttons((fit ? [("encaixar", keep("encaixar") { GlassButton("Encaixar", icon: "viewfinder", main: true, size: 12) { [weak self] in self?.snap() } })] : []) + (p == .front || p == .light ? [] : [("ia:" + p.rawValue, GlassButton(p == .arm ? "Tirar o braço da foto" : "Consertar com IA", icon: "wand.and.stars", size: 12) { [weak self] in self?.copy(Order.fix(p)) })]))
        default:
            field("Nome do tema", pack.name, 1); field("Seu nome ou apelido", pack.author, 2); y += 4
            buttons([("mais", keep("mais") { GlassButton("Mais detalhes", icon: "slider.horizontal.3", size: 11.5) { [weak self] in self?.more.toggle(); self?.fill() } })], more ? 10 : 22)
            if more {
                field("Seu site (https://…)", pack.link, 3)
                menu("origem", [("Gerada por IA", "ai"), ("Fotografia minha", "photo"), ("Desenho", "drawing"), ("Imagem 3D", "3d"), ("Mistura", "mixed")], pack.source) { [weak self] in self?.pack.source = $0; self?.dirty = true }
                menu("licenca", [("Livre, sem crédito (CC0)", "CC0-1.0"), ("Livre, com crédito (CC BY)", "CC-BY-4.0"), ("Com crédito, sem uso comercial (CC BY-NC)", "CC-BY-NC-4.0"), ("Só para mim", "")] + (["", "CC0-1.0", "CC-BY-4.0", "CC-BY-NC-4.0"].contains(pack.license) ? [] : [(pack.license, pack.license)]), pack.license) { [weak self] in self?.pack.license = $0; self?.dirty = true }; y += 14
            }
            buttons([("salvar", keep("salvar") { GlassButton("Salvar e usar", icon: "checkmark", main: true, size: 12.5) { [weak self] in self?.save(use: true) } })] + (shares ? [("exportar", keep("exportar") { GlassButton("Exportar", icon: "square.and.arrow.up", size: 12.5) { [weak self] in self?.export() } })] : []), 12)
            if shares { text("Compartilhe só imagens que você pode usar.", 11.5, 0.45) }
        }
        page.frame = CGRect(x: 0, y: 0, width: w, height: y + 10); side.contentView.scroll(to: at); side.reflectScrolledClipView(side.contentView); win.invalidateCursorRects(for: page)
    }
    private func turn(_ t: Bool) { guard t != tall else { return }; tall = t; marks.pick = nil; drawing = nil; place(); fill(); stageUp(keep: false) }
    /// The prompt and the guide go straight to the clipboard: nothing has to become a file.
    private func hand(_ n: Int) {
        let b = Studio.board; b.clearContents()
        if n == 0 { b.setString(order.text, forType: .string) } else if let i = Guide.image(tall: order.tall, count: order.count), let d = NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:]) { b.setData(d, forType: .png) }
        copied.insert(n); say(tr(n == 0 ? "Pedido copiado." : "Molde copiado.")); fill()
    }
    func textDidChange(_ n: Notification) { if let t = n.object as? NSTextView { order.idea = String(t.string.prefix(1500)); t.enclosingScrollView?.superview?.needsDisplay = true; if copied.contains(0) { copied.remove(0); (kept["passo0"] as? Beat)?.done = false } } }
    func controlTextDidChange(_ n: Notification) {
        guard let f = n.object as? NSTextField else { return }; let s = f.stringValue; dirty = true
        switch f.tag { case 1: pack.name = String(s.prefix(60)); case 2: pack.author = String(s.prefix(80)); default: pack.link = String(s.prefix(200)) }
    }
    private func copy(_ t: String) { Studio.board.clearContents(); Studio.board.setString(t, forType: .string); say(tr("Pedido copiado. Cole na sua IA junto com a foto.")) }

    // MARK: Pieces

    func has(_ p: Part, _ l: Layout) -> Bool { switch p { case .light: l.light != nil; case .arm: l.arm != nil; case .shelf: !l.shelf.isEmpty; case .lyrics: l.lyrics != nil; case .front: !l.front.isEmpty; default: true } }
    private func put(_ p: Part, _ on: Bool) {
        part = p; guard let l = now else { return }; let f = Layout.fresh(l.size)
        change(keep: p != .shelf, refill: true) { s in
            switch p {
            case .light: s.now?.light = on ? f.light : nil
            case .arm: s.now?.arm = on ? l.disc.pull(l.disc.at(1.12, -0.62, Arm.h)) : nil; s.now?.post = l.disc.painted
            case .shelf: s.now?.shelf = on ? f.shelf : []
            case .lyrics: s.now?.lyrics = on ? f.lyrics : nil
            default: break
            }
        }
    }
    private func count(_ d: Int) {
        guard var l = now else { return }
        let n = l.shelf.count + d; guard (1...8).contains(n) else { return }
        let boxes = l.shelf.map(Quad.box); if Set(boxes.map { Int($0.midY / max(1, $0.height * 0.5)) }).count == 1, !l.shelfBlank { l.shelf = Guide.row(l.shelf, n) } // in a single row, they all fit in the same space
        else if d < 0 { l.shelf.removeLast() } else if let last = l.shelf.last {
            let b = Quad.box(last), gap = l.shelf.count > 1 ? b.minX - Quad.box(l.shelf[l.shelf.count - 2]).minX : b.width * 1.12; var dx = gap, dy: CGFloat = 0
            if b.maxX + dx > l.W { dx = Quad.box(l.shelf[0]).minX - b.minX; dy = b.height * 1.15 } // doesn't fit alongside: start another row
            l.shelf.append(last.map { CGPoint(x: $0.x + dx, y: $0.y + dy) })
        }
        guard l.sane else { return }; change(refill: true) { $0.now = l }
    }
    func snap() {
        guard var l = now, let i = pack.pics[l.image], let s = Sense(i, l) else { return }; let was = l
        switch part {
        case .record: l.fit(s); l.disc.pin = nil; l.crop()
        case .cover: if let q = s.snap(l.sleeve) { l.sleeve = q; l.crop() }
        case .shelf: l.shelf = l.shelf.map { s.snap($0) ?? $0 }
        default: return
        }
        guard l != was, l.sane else { return say(tr(l == was ? "Já está encaixado." : "Não achei a borda. Chegue mais perto e tente de novo."), bad: l != was) }
        if part == .record { guessed.remove(tall) }; change(refill: false) { $0.now = l }; marks.glide(from: was); say(tr("Encaixado."))
    }
}

// MARK: - Markers on top of the room

/// Handles of each piece. All math is in theme pixels.
final class Marks: NSView {
    weak var studio: Studio?
    struct Grip: Equatable { let part: Part, n, i: Int }
    var pick: Grip?
    private var from: (p: CGPoint, l: Layout, body: Part?, n: Int)?, over = CGPoint.zero, bare = false, near: Part?
    /// The glow of each outline and the markers' trip from one fit to another.
    private var level: [Part: CGFloat] = [:], link: CADisplayLink?, trip: (from: Layout, at: Double)?
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    init() { super.init(frame: .zero); wantsLayer = true; addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: nil)); setAccessibilityElement(true); setAccessibilityRole(.group); setAccessibilityLabel(tr("Peças do tema")) }
    required init?(coder: NSCoder) { nil }
    func stir() { needsDisplay = true; if link == nil { link = displayLink(target: self, selector: #selector(beat)); link?.add(to: .main, forMode: .common) }; link?.isPaused = false }
    /// The markers slide from where they were to the new fit.
    func glide(from l: Layout) { if !Studio.still { trip = (l, CACurrentMediaTime()) }; stir() }
    private func aim(_ p: Part) -> CGFloat { let work = studio?.step == 1; return work && p == studio?.part ? 1 : p == near ? 0.85 : work ? 0.3 : 0 } // outside the pieces the stage stays clean
    @objc private func beat() {
        var busy = trip != nil; if let t = trip, CACurrentMediaTime() - t.at > 0.6 { trip = nil }
        for p in Part.allCases { let to = aim(p), v = level[p] ?? 0, n = Studio.still || abs(to - v) < 0.02 ? to : v + (to - v) * 0.22; if n != v { level[p] = n; busy = true } }
        needsDisplay = true; if !busy { link?.isPaused = true }
    }
    override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); if window == nil { link?.invalidate(); link = nil } }
    private var k: CGFloat { bounds.width / (studio?.now?.W ?? 1) }
    private func view(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x * k, y: p.y * k) }
    private func photo(_ e: NSEvent) -> CGPoint { let p = convert(e.locationInWindow, from: nil); return CGPoint(x: p.x / k, y: p.y / k) }

    private func grips(_ p: Part, _ l: Layout) -> [(Grip, CGPoint)] {
        func g(_ i: Int, _ at: CGPoint, _ n: Int = 0) -> (Grip, CGPoint) { (Grip(part: p, n: n, i: i), at) }
        switch p {
        case .light: return l.light.map { [g(0, $0)] } ?? []
        case .record: let o = l.disc.oval; return [g(4, CGPoint(x: l.disc.cx, y: l.disc.cy)), g(0, o.left), g(1, o.right), g(2, o.top), g(3, o.bottom)]
        case .arm: return l.arm.map { [g(0, $0)] } ?? []
        case .cover: return l.sleeve.enumerated().map { g($0.offset, $0.element) }
        case .shelf: return l.shelf.enumerated().flatMap { n, q in q.enumerated().map { g($0.offset, $0.element, n) } }
        case .lyrics: return l.lyrics.map { Quad.of($0).enumerated().map { g($0.offset, $0.element) } } ?? []
        case .front: return l.front.enumerated().flatMap { n, q in q.enumerated().map { g($0.offset, $0.element, n) } }
        }
    }
    private func shapes(_ p: Part, _ l: Layout) -> [[CGPoint]] {
        switch p {
        case .record: let d = l.disc; return [(0..<90).map { let t = CGFloat($0) / 45 * .pi; return d.at(cos(t), sin(t)) }]
        case .cover: return [l.sleeve]
        case .shelf: return l.shelf
        case .lyrics: return l.lyrics.map { [Quad.of($0)] } ?? []
        case .front: return l.front
        case .light: return l.light.map { c in [(0..<40).map { let t = CGFloat($0) / 20 * .pi; return CGPoint(x: c.x + 22 / k * cos(t), y: c.y + 22 / k * sin(t)) }] } ?? []
        case .arm: return l.arm.map { c in [(0..<40).map { let t = CGFloat($0) / 20 * .pi; return CGPoint(x: c.x + 13 / k * cos(t), y: c.y + 13 / k * sin(t)) }] } ?? []
        }
    }
    private func inside(_ q: [CGPoint], _ p: CGPoint) -> Bool { let c = CGMutablePath(); c.addLines(between: q); c.closeSubpath(); return c.contains(p) }

    override func draw(_ dirty: NSRect) {
        guard let s = studio, var l = s.now, !bare, let c = NSGraphicsContext.current?.cgContext else { return }
        if let t = trip { let x = min(1, (CACurrentMediaTime() - t.at) / 0.6); l = .mix(t.from, l, 1 - pow(1 - x, 4)) }
        func line(_ q: [CGPoint], _ color: NSColor, _ w: CGFloat, close: Bool = true) {
            let p = CGMutablePath(); p.addLines(between: q.map(view)); if close { p.closeSubpath() }
            c.addPath(p); c.setStrokeColor(rgba(0, 0, 0, 0.45 * color.alphaComponent)); c.setLineWidth(w + 2); c.strokePath(); c.addPath(p); c.setStrokeColor(color.cgColor); c.setLineWidth(w); c.strokePath()
        }
        for p in Part.allCases.filter({ $0 != s.part }) + [s.part] {
            let on = p == s.part, all = shapes(p, l), v = level[p] ?? 0, color = p.color.withAlphaComponent(v)
            for q in all { if on, p != .record { c.addLines(between: q.map(view)); c.closePath(); c.setFillColor(p.color.withAlphaComponent(0.1 * v).cgColor); c.fillPath() }; line(q, color, 1 + max(0, v - 0.3) * 1.4) }
            if on, v > 0.02, p == .record { // the label and the cross help to see whether the perspective matches
                let d = l.disc; c.setLineDash(phase: 0, lengths: [4, 4]); line((0..<60).map { let t = CGFloat($0) / 30 * .pi; return d.at(0.345 * cos(t), 0.345 * sin(t)) }, color.withAlphaComponent(0.8), 1)
                line([d.at(-1, 0), d.at(1, 0)], color.withAlphaComponent(0.6), 1, close: false); line([d.at(0, -1), d.at(0, 1)], color.withAlphaComponent(0.6), 1, close: false); c.setLineDash(phase: 0, lengths: [])
            }
            if v > 0.45, let q = all.first { // the name only shows on the chosen piece and on the one under the mouse
                c.saveGState(); c.setAlpha((v - 0.45) / 0.55); defer { c.restoreGState() }
                let b = Quad.box(q.map(view)), t = NSAttributedString(string: tr(p.title), attributes: [.font: NSFont.systemFont(ofSize: 11, weight: .semibold), .foregroundColor: NSColor.black.withAlphaComponent(0.85)]), z = t.size()
                let r = CGRect(x: min(max(2, b.minX), bounds.maxX - z.width - 14), y: b.minY > 22 ? b.minY - 21 : min(b.minY + 5, bounds.maxY - 18), width: z.width + 12, height: 17)
                c.addPath(CGPath(roundedRect: r, cornerWidth: 8, cornerHeight: 8, transform: nil)); c.setFillColor(p.color.cgColor); c.fillPath(); t.draw(at: CGPoint(x: r.minX + 6, y: r.minY + 1.5))
            }
            guard on, v > 0.02 else { continue }
            for (g, at) in grips(p, l) {
                c.setAlpha(level[p] ?? 1); defer { c.setAlpha(1) }; let v = view(at), r: CGFloat = g == pick ? 7.5 : 6, e = CGRect(x: v.x - r, y: v.y - r, width: 2 * r, height: 2 * r)
                c.setFillColor(rgba(255, 255, 255)); c.setStrokeColor(p.color.cgColor); c.setLineWidth(g == pick ? 3.5 : 2.5); c.setShadow(offset: .zero, blur: 4, color: rgba(0, 0, 0, 0.6)); c.fillEllipse(in: e); c.setShadow(offset: .zero, blur: 0, color: nil); c.strokeEllipse(in: e)
            }
        }
        if let d = s.drawing {
            if !d.isEmpty { line(d + [over], Part.front.color, 2, close: false) }
            for (i, p) in d.enumerated() { let v = view(p), r: CGFloat = i == 0 ? 7 : 4; c.setFillColor(i == 0 ? Part.front.color.cgColor : rgba(255, 255, 255)); c.fillEllipse(in: CGRect(x: v.x - r, y: v.y - r, width: 2 * r, height: 2 * r)) }
        }
    }

    // MARK: Mouse and keyboard

    private func close(_ p: CGPoint, _ l: Layout, _ part: Part, _ r: CGFloat) -> Grip? { grips(part, l).map { ($0.0, hypot($0.1.x - p.x, $0.1.y - p.y) * k) }.filter { $0.1 < r }.min { $0.1 < $1.1 }?.0 }
    private func hit(_ p: CGPoint, _ l: Layout, _ s: Studio) -> (Grip?, Part, Int)? {
        if let g = close(p, l, s.part, 14) { return (g, s.part, g.n) }
        for q in [s.part] + [.light, .arm, .front, .record, .cover, .shelf, .lyrics].filter({ $0 != s.part }) { if let n = shapes(q, l).firstIndex(where: { inside($0, p) }) { return (nil, q, n) } }
        return nil
    }
    override func mouseDown(with e: NSEvent) {
        window?.makeFirstResponder(self); guard let s = studio, let l = s.now else { return }; let p = photo(e)
        if var d = s.drawing {
            if d.count > 2, hypot(d[0].x - p.x, d[0].y - p.y) * k < 12 || e.clickCount == 2 { s.drawing = nil; s.change(refill: true) { if $0.now!.front.count < 12 { $0.now!.front.append(d) } } }
            else if d.count < 300 { d.append(p); s.drawing = d; over = p }
            needsDisplay = true; return
        }
        guard let (g, part, n) = hit(p, l, s) else { pick = nil; needsDisplay = true; return }
        s.go(1); s.part = part; pick = g; s.remember(); from = (p, l, g == nil ? part : nil, n); needsDisplay = true
    }
    override func mouseDragged(with e: NSEvent) { guard let f = from else { return }; let p = photo(e); NSCursor.closedHand.set(); move(f.l, CGPoint(x: p.x - f.p.x, y: p.y - f.p.y), body: f.body, n: f.n, square: e.modifierFlags.contains(.shift)) }
    override func mouseUp(with e: NSEvent) { if from != nil { studio?.forget() }; from = nil; cursor(e) }
    override func mouseMoved(with e: NSEvent) { over = photo(e); if studio?.drawing != nil { needsDisplay = true }; cursor(e) }
    override func mouseExited(with e: NSEvent) { near = nil; stir(); NSCursor.arrow.set() }
    /// Pointing hand to choose, open hand to drag what is already chosen.
    private func cursor(_ e: NSEvent) {
        guard let s = studio, let l = s.now else { return }; let h = s.drawing == nil ? hit(photo(e), l, s) : nil; if h?.1 != near { near = h?.1; stir() }
        (s.drawing != nil ? NSCursor.crosshair : h.map { $0.1 == s.part ? .openHand : .pointingHand } ?? .arrow).set()
    }

    /// Everything starts from how it was when the drag began: nothing piles up.
    private func move(_ was: Layout, _ d: CGPoint, body: Part?, n: Int, square: Bool = false) {
        guard let s = studio else { return }; var l = was; func go(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x + d.x, y: p.y + d.y) }
        if let body {
            switch body {
            case .light: l.light = was.light.map(go)
            case .arm: l.arm = was.arm.map { was.disc.pull(go($0)) }
            case .record: var o = was.disc.oval; o.c = go(o.c); l.turn(s.disc(o, from: was.disc))
            case .cover: l.sleeve = was.sleeve.map(go)
            case .shelf: if square { l.shelf[n] = was.shelf[n].map(go) } else { l.shelf = was.shelf.map { $0.map(go) } } // Shift moves just one
            case .lyrics: l.lyrics = was.lyrics?.offsetBy(dx: d.x, dy: d.y)
            case .front: l.front[n] = was.front[n].map(go)
            }
            return s.edit(l, record: body == .record)
        }
        guard let g = pick else { return }
        switch g.part {
        case .light: l.light = was.light.map(go)
        case .arm: l.arm = was.arm.map { was.disc.pull(go($0)) }
        case .cover: l.sleeve[g.i] = go(was.sleeve[g.i])
        case .shelf: l.shelf[g.n][g.i] = go(was.shelf[g.n][g.i])
        case .front: l.front[g.n][g.i] = go(was.front[g.n][g.i])
        case .lyrics:
            guard let b = was.lyrics else { return }; let q = Quad.of(b), p = go(q[g.i]), o = q[(g.i + 2) % 4]; l.lyrics = CGRect(x: min(p.x, o.x), y: min(p.y, o.y), width: abs(p.x - o.x), height: abs(p.y - o.y))
        case .record: // each side moves on its own and the opposite one stays put, like dressing the edge
            var o = was.disc.oval; let L = o.left, R = o.right, T = o.top, B = o.bottom
            switch g.i {
            case 0: let x = min(L.x + d.x, R.x - 60); o.c.x = (x + R.x) / 2; o.w = (R.x - x) / 2
            case 1: let x = max(R.x + d.x, L.x + 60); o.c.x = (x + L.x) / 2; o.w = (x - L.x) / 2
            case 2: let t = CGPoint(x: T.x + d.x, y: min(T.y + d.y, B.y - 12)); o.c = CGPoint(x: (t.x + B.x) / 2, y: (t.y + B.y) / 2); o.low = CGPoint(x: (B.x - t.x) / 2, y: (B.y - t.y) / 2)
            case 3: let b = CGPoint(x: B.x + d.x, y: max(B.y + d.y, T.y + 12)); o.c = CGPoint(x: (T.x + b.x) / 2, y: (T.y + b.y) / 2); o.low = CGPoint(x: (b.x - T.x) / 2, y: (b.y - T.y) / 2)
            default: l.turn(s.disc(o, from: was.disc, k: Disc.depth(o, pinAt: was.disc.cy + d.y))); return s.edit(l, record: true, pin: true)
            }
            l.turn(s.disc(o, from: was.disc)); return s.edit(l, record: true)
        }
        s.edit(l)
    }
    override func keyDown(with e: NSEvent) {
        guard let s = studio, let l = s.now else { return super.keyDown(with: e) }
        let far: CGFloat = e.modifierFlags.contains(.shift) ? 10 : 1, d: [NSEvent.SpecialKey: CGPoint] = [.leftArrow: .init(x: -far, y: 0), .rightArrow: .init(x: far, y: 0), .upArrow: .init(x: 0, y: -far), .downArrow: .init(x: 0, y: far)]
        if let k = e.specialKey, let v = d[k] { s.remember(); return move(l, v, body: pick == nil ? s.part : nil, n: pick?.n ?? 0) }
        if e.charactersIgnoringModifiers == "\u{1B}", s.drawing != nil { s.drawing = nil; needsDisplay = true; return s.fill() }
        if e.charactersIgnoringModifiers == " " { if !e.isARepeat { bare = true; needsDisplay = true }; return } // space: look without the markers
        super.keyDown(with: e)
    }
    override func keyUp(with e: NSEvent) { if bare { bare = false; needsDisplay = true } }
}

// MARK: - Panel pieces

/// Area with the origin at the top, which also takes dropped photos.
final class Floor: NSView {
    var act: (() -> Void)?, drop: ((Data) -> Void)?, keys: ((NSEvent) -> Bool)?
    static let jpeg = NSPasteboard.PasteboardType("public.jpeg")
    /// A copied or dragged image: a file, a screenshot, an image from the browser.
    static func grab(_ b: NSPasteboard) -> Data? {
        if let u = (b.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL])?.first { return UTType(filenameExtension: u.pathExtension)?.conforms(to: .image) == true ? try? Data(contentsOf: u, options: .mappedIfSafe) : nil } // a copied file also brings along the drawing of its icon
        return b.data(forType: .png) ?? b.data(forType: jpeg) ?? b.data(forType: .tiff) ?? b.data(forType: .init("public.heic"))
    }
    override func performKeyEquivalent(with e: NSEvent) -> Bool { keys?(e) == true || super.performKeyEquivalent(with: e) }
    var dashed = false { didSet { needsDisplay = true } }
    private var hot = false { didSet { needsDisplay = true } }
    override var isFlipped: Bool { true }
    override func layout() { super.layout(); act?() }
    override func draw(_ r: NSRect) {
        guard drop != nil, dashed || hot else { return }
        let p = NSBezierPath(roundedRect: bounds.insetBy(dx: 2, dy: 2), xRadius: 18, yRadius: 18); p.lineWidth = 2; p.setLineDash([9, 7], count: 2, phase: 0); (hot ? Bar.amber : NSColor(white: 1, alpha: 0.25)).setStroke(); p.stroke()
    }
    override func draggingEntered(_ s: NSDraggingInfo) -> NSDragOperation { hot = true; return .copy }
    override func draggingExited(_ s: NSDraggingInfo?) { hot = false }
    override func performDragOperation(_ s: NSDraggingInfo) -> Bool {
        hot = false; guard let d = Floor.grab(s.draggingPasteboard) else { return false }; drop?(d); return true
    }
}

private final class Pick: NSPopUpButton {
    private var act: (String) -> Void = { _ in }, ids: [String] = []
    convenience init(_ l: [(String, String)], _ on: String, _ w: CGFloat, _ act: @escaping (String) -> Void) {
        self.init(frame: CGRect(x: 0, y: 0, width: w, height: 28), pullsDown: false); self.act = act; ids = l.map(\.1); for x in l { menu?.addItem(withTitle: x.0, action: nil, keyEquivalent: "") }; selectItem(at: ids.firstIndex(of: on) ?? 0); target = self; action = #selector(fire)
    }
    @objc private func fire() { act(ids[indexOfSelectedItem]) }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
}

/// Picker with a pill that slides from one option to another.
private final class Slide: NSView {
    private let act: (Int) -> Void, pill = Still(), names: [NSTextField]
    private(set) var on = -1
    override var isFlipped: Bool { true }
    init(_ l: [String], _ w: CGFloat, _ act: @escaping (Int) -> Void) {
        self.act = act; names = l.map { words($0, 12.5, .semibold, 0.55) }; super.init(frame: CGRect(x: 0, y: 0, width: w, height: 34)); wantsLayer = true; layer?.cornerRadius = 17; layer?.backgroundColor = rgba(255, 255, 255, 0.07)
        pill.cornerRadius = 14; pill.backgroundColor = rgba(255, 255, 255, 0.17); layer?.addSublayer(pill); let c = w / CGFloat(l.count)
        for (i, n) in names.enumerated() { n.frame.origin = CGPoint(x: (c * CGFloat(i) + (c - n.frame.width) / 2).rounded(), y: ((34 - n.frame.height) / 2).rounded()); n.wantsLayer = true; addSubview(n) }
        setAccessibilityElement(true); setAccessibilityRole(.radioGroup)
    }
    required init?(coder: NSCoder) { nil }
    func go(_ i: Int) {
        guard i != on else { return }; let fresh = on < 0 || Studio.still, c = bounds.width / CGFloat(names.count), to = CGRect(x: c * CGFloat(i) + 3, y: 3, width: c - 6, height: 28); on = i
        if !fresh { spring(pill, "position.x", pill.presentation()?.position.x ?? pill.position.x, to.midX, stiff: 300, damp: 26) }; pill.frame = to
        for (j, n) in names.enumerated() { let a: CGFloat = j == i ? 0.98 : 0.55; if fresh { n.alphaValue = a / 0.98 } else { NSAnimationContext.runAnimationGroup { $0.duration = 0.2; n.animator().alphaValue = a / 0.98 } }; n.textColor = NSColor(white: 1, alpha: 0.98) }
        setAccessibilityValue(names[i].stringValue)
    }
    override func hitTest(_ p: NSPoint) -> NSView? { !isHidden && frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) { let i = min(names.count - 1, max(0, Int(convert(e.locationInWindow, from: nil).x / (bounds.width / CGFloat(names.count))))); guard i != on else { return }; go(i); act(i) }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
    override func accessibilityPerformPress() -> Bool { let i = (on + 1) % names.count; go(i); act(i); return true }
}

/// All the pieces in a row of icons. The chosen one gets the pill; one that is off stays dimmed.
private final class Dock: NSView {
    private let act: (Part) -> Void, pill = Still(), pics: [NSImageView], side: CGFloat
    private var on: Part?
    override var isFlipped: Bool { true }
    init(_ w: CGFloat, _ act: @escaping (Part) -> Void) {
        self.act = act; side = w / CGFloat(Part.allCases.count)
        pics = Part.allCases.map { p in let i = NSImageView(image: NSImage(systemSymbolName: p.icon, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 15, weight: .semibold)) ?? NSImage()); i.contentTintColor = p.color; return i }
        super.init(frame: CGRect(x: 0, y: 0, width: w, height: 42)); wantsLayer = true; pill.cornerRadius = 13; layer?.addSublayer(pill)
        for (i, v) in pics.enumerated() { let p = Part.allCases[i], b = Hit(tr(p.title)) { [weak self] in self?.act(p) }; b.frame = cell(i); v.frame = CGRect(x: b.frame.midX - 14, y: 8, width: 28, height: 26); v.wantsLayer = true; addSubview(v); addSubview(b) }
    }
    required init?(coder: NSCoder) { nil }
    private func cell(_ i: Int) -> CGRect { CGRect(x: side * CGFloat(i), y: 0, width: side, height: 42) }
    func show(_ p: Part, off: Set<Part>) {
        let i = Part.allCases.firstIndex(of: p)!, to = cell(i).insetBy(dx: 1, dy: 1), fresh = on == nil || Studio.still, color = p.color.withAlphaComponent(0.2).cgColor
        if p != on { if !fresh { spring(pill, "position.x", pill.presentation()?.position.x ?? pill.position.x, to.midX, stiff: 300, damp: 25); let a = CABasicAnimation(keyPath: "backgroundColor"); a.fromValue = pill.presentation()?.backgroundColor; a.duration = 0.25; pill.add(a, forKey: "c") }; pill.frame = to; pill.backgroundColor = color; on = p }
        for (j, v) in pics.enumerated() { let q = Part.allCases[j]; v.alphaValue = off.contains(q) ? 0.3 : q == p ? 1 : 0.75 }
    }
}
/// Clickable area with no drawing, with a name for whoever hovers or uses VoiceOver.
private class Hit: NSView {
    private let act: () -> Void
    init(_ name: String, _ act: @escaping () -> Void) { self.act = act; super.init(frame: .zero); toolTip = name; setAccessibilityElement(true); setAccessibilityRole(.button); setAccessibilityLabel(name) }
    required init?(coder: NSCoder) { nil }
    override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) {}
    override func mouseUp(with e: NSEvent) { if bounds.contains(convert(e.locationInWindow, from: nil)) { act() } }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
    override func accessibilityPerformPress() -> Bool { act(); return true }
}

/// − 4 +
private final class Step: NSView {
    private let n = words("8", 14, .semibold, 0.95)
    override var isFlipped: Bool { true }
    init(_ act: @escaping (Int) -> Void) {
        super.init(frame: CGRect(x: 0, y: 0, width: 104, height: 32)); wantsLayer = true; layer?.cornerRadius = 16; layer?.backgroundColor = rgba(255, 255, 255, 0.07); n.alignment = .center; n.wantsLayer = true; n.frame = CGRect(x: 32, y: 7, width: 40, height: 18); addSubview(n)
        for (i, t) in ["minus", "plus"].enumerated() {
            let v = NSImageView(image: NSImage(systemSymbolName: t, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 12, weight: .bold)) ?? NSImage()), b = Hit(tr(i == 0 ? "Menos" : "Mais")) { act(i == 0 ? -1 : 1) }
            v.contentTintColor = NSColor(white: 1, alpha: 0.85); b.frame = CGRect(x: i == 0 ? 0 : 68, y: 0, width: 36, height: 32); v.frame = b.frame; addSubview(v); addSubview(b)
        }
    }
    required init?(coder: NSCoder) { nil }
    func show(_ v: Int) { let t = "\(v)"; guard t != n.stringValue else { return }; if !Studio.still { let a = CATransition(); a.type = .push; a.subtype = v > (Int(n.stringValue) ?? 0) ? .fromTop : .fromBottom; a.duration = 0.18; n.layer?.add(a, forKey: "n") }; n.stringValue = t }
}

/// Ready-made colors, with a sliding ring, and a last one to pick any other. The first is automatic.
private final class Dots: NSView {
    private let list: [Int?], act: (Int?) -> Void, ring = Still(), well: Well
    private var ready = false
    override var isFlipped: Bool { true }
    init(_ l: [Int?], _ name: String, _ act: @escaping (Int?) -> Void) {
        list = l; self.act = act; well = Well(name) { _ in }; let d: CGFloat = 31
        super.init(frame: CGRect(x: 0, y: 0, width: d * CGFloat(l.count) + 34, height: 32)); wantsLayer = true; well.act = { [weak self] in self?.pick($0) }
        ring.borderWidth = 2; ring.borderColor = rgba(255, 255, 255, 0.95); ring.cornerRadius = 14; layer?.addSublayer(ring)
        for (i, c) in l.enumerated() {
            let b = Hit(tr(c == nil ? "Automática" : name)) { [weak self] in self?.pick(c) }; b.frame = CGRect(x: d * CGFloat(i), y: 0, width: d, height: 32); b.wantsLayer = true
            let o = Still(); o.frame = CGRect(x: 5.5, y: 6, width: 20, height: 20); o.cornerRadius = 10; o.borderWidth = 0.5; o.borderColor = rgba(255, 255, 255, 0.4); o.backgroundColor = c.map { hex($0) } ?? rgba(255, 255, 255, 0.12); addSubview(b); b.layer?.addSublayer(o)
            if c == nil { let t = words("A", 11, .bold, 0.9); t.frame.origin = CGPoint(x: 15.5 - t.frame.width / 2, y: 16 - t.frame.height / 2); addSubview(t, positioned: .below, relativeTo: b) }
        }
        well.frame = CGRect(x: d * CGFloat(l.count) + 2, y: 0, width: 31, height: 32); addSubview(well)
    }
    required init?(coder: NSCoder) { nil }
    private func pick(_ c: Int?) { show(c); act(c) }
    @discardableResult func show(_ c: Int?) -> Self {
        let i = list.firstIndex { $0 == c }, to = i.map { CGRect(x: 31 * CGFloat($0) + 1.5, y: 2, width: 28, height: 28) }; if let c, i == nil { well.color = NSColor(cgColor: hex(c)) ?? .white }
        if let to { if ready, !Studio.still, ring.opacity > 0 { spring(ring, "position.x", ring.presentation()?.position.x ?? ring.position.x, to.midX, stiff: 320, damp: 25) }; ring.frame = to }; ring.opacity = to == nil ? 0 : 1; ready = true; return self
    }
}
/// Color wheel: opens the system picker.
private final class Well: NSView {
    var act: (Int) -> Void = { _ in }, color = NSColor.white
    init(_ name: String, _ act: @escaping (Int) -> Void) {
        self.act = act; super.init(frame: CGRect(x: 0, y: 0, width: 31, height: 32)); wantsLayer = true
        let g = CAGradientLayer(); g.type = .conic; g.startPoint = CGPoint(x: 0.5, y: 0.5); g.endPoint = CGPoint(x: 0.5, y: 0); g.colors = (0...6).map { NSColor(hue: CGFloat($0) / 6, saturation: 0.75, brightness: 1, alpha: 1).cgColor }; g.frame = CGRect(x: 5.5, y: 6, width: 20, height: 20); g.cornerRadius = 10; layer?.addSublayer(g)
        let b = Hit(tr("Outra cor")) { [weak self] in guard let self else { return }; let p = NSColorPanel.shared; p.setTarget(nil); p.color = color; p.showsAlpha = false; p.isContinuous = true; p.setTarget(self); p.setAction(#selector(fire(_:))); p.orderFront(nil) }; b.frame = bounds; addSubview(b)
    }
    required init?(coder: NSCoder) { nil }
    override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); if window == nil, NSColorPanel.sharedColorPanelExists { NSColorPanel.shared.setTarget(nil) } } // the piece left the screen: the picker no longer touches it
    @objc private func fire(_ p: NSColorPanel) { guard let c = p.color.usingColorSpace(.sRGB) else { return }; func n(_ v: CGFloat) -> Int { Int((max(0, min(1, v)) * 255).rounded()) }; act(n(c.redComponent) << 16 | n(c.greenComponent) << 8 | n(c.blueComponent)) }
}

/// Slot for a photo: the thumbnail, or a + waiting for it.
private final class Slot: NSView {
    private let pic = Still(), dash = CAShapeLayer(), plus = words("+", 22, .light, 0.5), name: NSTextField, box: CGRect
    override var isFlipped: Bool { true }
    init(_ tall: Bool, _ act: @escaping () -> Void) {
        name = words(tr(tall ? "Em pé" : "Deitada"), 11, .medium, 0.6); box = CGRect(x: 0, y: 0, width: tall ? 54 : 171, height: 96); super.init(frame: CGRect(x: 0, y: 0, width: box.width, height: 116)); wantsLayer = true
        dash.path = CGPath(roundedRect: box.insetBy(dx: 1, dy: 1), cornerWidth: 12, cornerHeight: 12, transform: nil); dash.fillColor = rgba(255, 255, 255, 0.04); dash.strokeColor = rgba(255, 255, 255, 0.25); dash.lineDashPattern = [5, 4]; dash.lineWidth = 1.2; layer?.addSublayer(dash)
        pic.frame = box; pic.cornerRadius = 12; pic.masksToBounds = true; pic.contentsGravity = .resizeAspectFill; pic.borderColor = Bar.amber.cgColor; layer?.addSublayer(pic)
        plus.frame.origin = CGPoint(x: (box.width - plus.frame.width) / 2, y: (box.height - plus.frame.height) / 2); name.frame.origin = CGPoint(x: (box.width - name.frame.width) / 2, y: 101); addSubview(plus); addSubview(name)
        let b = Hit(name.stringValue, act); b.frame = bounds; addSubview(b)
    }
    required init?(coder: NSCoder) { nil }
    func show(_ i: CGImage?, on: Bool) {
        if let i, pic.contents == nil, !Studio.still { let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = 0; a.duration = 0.3; pic.add(a, forKey: "o"); _ = i }
        pic.contents = i; pic.isHidden = i == nil; dash.isHidden = i != nil; plus.isHidden = i != nil; pic.borderWidth = on ? 2.5 : 0
    }
}

/// One step of the prompt: the number turns into a check mark once done.
private final class Beat: NSView {
    private let dot = Still(), n: NSTextField, tick: NSImageView, back = Still()
    var done = false { didSet { guard done != oldValue else { return }; tick.isHidden = !done; n.isHidden = done; dot.backgroundColor = done ? Bar.amber.cgColor : rgba(255, 255, 255, 0.14); if done, !Studio.still { spring(dot, "transform.scale", 0.5, 1, stiff: 380, damp: 14); if let l = tick.layer { spring(l, "transform.scale", 0.2, 1, stiff: 380, damp: 16) } } } }
    override var isFlipped: Bool { true }
    init(_ i: Int, _ t: String, _ w: CGFloat, _ act: @escaping () -> Void) {
        n = words("\(i)", 11.5, .bold, 0.9); tick = NSImageView(image: NSImage(systemSymbolName: "checkmark", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 10.5, weight: .heavy)) ?? NSImage()); super.init(frame: CGRect(x: 0, y: 0, width: w, height: 40)); wantsLayer = true
        back.frame = bounds; back.cornerRadius = 13; back.backgroundColor = rgba(255, 255, 255, 0.07); layer?.addSublayer(back); dot.frame = CGRect(x: 10, y: 9, width: 22, height: 22); dot.cornerRadius = 11; dot.backgroundColor = rgba(255, 255, 255, 0.14); layer?.addSublayer(dot)
        n.frame.origin = CGPoint(x: 21 - n.frame.width / 2, y: 20 - n.frame.height / 2); tick.frame = dot.frame; tick.wantsLayer = true; tick.contentTintColor = NSColor(white: 0.1, alpha: 1); tick.isHidden = true
        let l = words(tr(t), 13, .semibold, 0.92), c = NSImageView(image: NSImage(systemSymbolName: "doc.on.doc", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 12, weight: .medium)) ?? NSImage()); l.frame.origin = CGPoint(x: 42, y: 20 - l.frame.height / 2); c.contentTintColor = NSColor(white: 1, alpha: 0.5); c.frame = CGRect(x: w - 34, y: 10, width: 20, height: 20)
        let b = Hit(l.stringValue, act); b.frame = bounds; for v in [n, tick, l, c, b] as [NSView] { addSubview(v) }; addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: nil))
    }
    required init?(coder: NSCoder) { nil }
    private func warm(_ a: CGFloat) { let f = CABasicAnimation(keyPath: "backgroundColor"); f.fromValue = back.presentation()?.backgroundColor; f.duration = 0.18; back.backgroundColor = rgba(255, 255, 255, a); back.add(f, forKey: "b") }
    override func mouseEntered(with e: NSEvent) { warm(0.13) }
    override func mouseExited(with e: NSEvent) { warm(0.07) }
}

private final class Field: NSView {
    let f = NSTextField(string: "")
    var text: String { get { f.stringValue } set { if f.stringValue != newValue { f.stringValue = newValue } } }
    init(_ hint: String, _ w: CGFloat, _ tag: Int, _ to: NSTextFieldDelegate) {
        super.init(frame: CGRect(x: 0, y: 0, width: w, height: 38)); wantsLayer = true; layer?.cornerRadius = 12; layer?.backgroundColor = rgba(255, 255, 255, 0.07)
        f.isBordered = false; f.drawsBackground = false; f.focusRingType = .none; f.font = .systemFont(ofSize: 13.5); f.textColor = NSColor(white: 1, alpha: 0.95); f.placeholderString = hint; f.tag = tag; f.delegate = to; f.setAccessibilityLabel(hint); f.cell?.usesSingleLineMode = true; f.cell?.isScrollable = true; f.frame = CGRect(x: 13, y: 9, width: w - 26, height: 20); addSubview(f)
    }
    /// Still to fill in: the field calls for attention and already takes the text.
    func ask() {
        window?.makeFirstResponder(f); guard !Studio.still else { return }
        let a = CAKeyframeAnimation(keyPath: "transform.translation.x"); a.values = [0, -7, 6, -4, 2, 0]; a.duration = 0.36; layer?.add(a, forKey: "falta")
    }
    required init?(coder: NSCoder) { nil }
}
/// The person's idea, with a dimmed example in its place.
private final class Idea: NSView {
    let view: NSTextView, box = NSTextView.scrollableTextView()
    override var isFlipped: Bool { true }
    init(_ w: CGFloat, _ to: NSTextViewDelegate) {
        view = box.documentView as! NSTextView; super.init(frame: CGRect(x: 0, y: 0, width: w, height: 66)); wantsLayer = true; layer?.cornerRadius = 12; layer?.backgroundColor = rgba(255, 255, 255, 0.07)
        box.frame = bounds; box.drawsBackground = false; box.hasVerticalScroller = false; view.drawsBackground = false; view.isRichText = false; view.font = .systemFont(ofSize: 13.5); view.textColor = NSColor(white: 1, alpha: 0.95); view.insertionPointColor = .white; view.textContainerInset = CGSize(width: 8, height: 10); view.delegate = to; view.setAccessibilityLabel(tr("Sua ideia")); addSubview(box)
    }
    required init?(coder: NSCoder) { nil }
    override func draw(_ r: NSRect) { if view.string.isEmpty { NSAttributedString(string: tr("Um trem noturno na neve"), attributes: [.font: NSFont.systemFont(ofSize: 13.5), .foregroundColor: NSColor(white: 1, alpha: 0.35)]).draw(at: CGPoint(x: 13, y: 10)) } }
}

/// The empty stage: says the one thing left to do.
private final class Hello: NSView {
    var pick: () -> Void = {}
    private let keys = NSView(), k = words("⌘ V", 26, .semibold, 0.95), a = words(tr("Cole uma foto"), 24, .semibold, 0.95), b = words(tr("ou arraste para cá"), 13.5, .regular, 0.5)
    private lazy var button = GlassButton("Escolher arquivo", size: 12.5) { [weak self] in self?.pick() }
    override var isFlipped: Bool { true }
    init() {
        super.init(frame: .zero); keys.wantsLayer = true; keys.layer?.cornerRadius = 18; keys.layer?.backgroundColor = rgba(255, 255, 255, 0.09); keys.layer?.borderWidth = 1; keys.layer?.borderColor = rgba(255, 255, 255, 0.2); keys.frame.size = CGSize(width: 104, height: 64); k.frame.origin = CGPoint(x: (104 - k.frame.width) / 2, y: (64 - k.frame.height) / 2); keys.addSubview(k)
        for v in [keys, a, b, button] as [NSView] { addSubview(v) }
    }
    required init?(coder: NSCoder) { nil }
    override func layout() { super.layout(); var y = bounds.midY - 110; for (v, g) in [(keys, 22), (a, 5), (b, 22), (button, 0)] as [(NSView, CGFloat)] { v.frame.origin = CGPoint(x: ((bounds.width - v.frame.width) / 2).rounded(), y: y.rounded()); y += v.frame.height + g } }
}

/// Short notice over the stage: rises, stays a little and fades.
private final class Toast: NSView {
    private let t = words("", 12.5, .semibold, 0.95, wrap: 420); private var turn = 0, area = CGRect.zero
    override var isFlipped: Bool { true }
    init() { super.init(frame: .zero); wantsLayer = true; layer?.cornerRadius = 18; layer?.backgroundColor = rgba(28, 24, 22, 0.94); layer?.borderWidth = 0.5; layer?.borderColor = rgba(255, 255, 255, 0.22); t.alignment = .center; addSubview(t); alphaValue = 0; setAccessibilityElement(false) }
    required init?(coder: NSCoder) { nil }
    override func hitTest(_ p: NSPoint) -> NSView? { nil }
    func seat(in r: CGRect) { area = r; frame.origin = CGPoint(x: (r.midX - frame.width / 2).rounded(), y: r.maxY - frame.height - 18) }
    func show(_ s: String, bad: Bool, in r: CGRect) {
        t.stringValue = s; t.textColor = bad ? NSColor(srgbRed: 1, green: 0.72, blue: 0.6, alpha: 1) : NSColor(white: 1, alpha: 0.95); let z = t.sizeThatFits(CGSize(width: 420, height: 200)); frame.size = CGSize(width: ceil(z.width) + 34, height: ceil(z.height) + 18); t.frame = CGRect(x: 17, y: 9, width: ceil(z.width), height: ceil(z.height)); seat(in: r); turn += 1; let me = turn
        NSAnimationContext.runAnimationGroup { $0.duration = 0.18; animator().alphaValue = 1 }; if let l = layer, !Studio.still { spring(l, "transform.translation.y", 14, 0, stiff: 300, damp: 22) }
        NSAccessibility.post(element: NSApp as Any, notification: .announcementRequested, userInfo: [.announcement: s, .priority: NSAccessibilityPriorityLevel.medium.rawValue])
        DispatchQueue.main.asyncAfter(deadline: .now() + (bad ? 6 : 3.2)) { [weak self] in guard let self, me == turn else { return }; NSAnimationContext.runAnimationGroup { $0.duration = 0.35; self.animator().alphaValue = 0 } }
    }
}

extension Layout {
    /// Halfway between two fits.
    static func mix(_ a: Layout, _ b: Layout, _ t: CGFloat) -> Layout {
        func n(_ x: CGFloat, _ y: CGFloat) -> CGFloat { x + (y - x) * t }
        func p(_ x: CGPoint, _ y: CGPoint) -> CGPoint { CGPoint(x: n(x.x, y.x), y: n(x.y, y.y)) }
        var o = b; o.disc.cx = n(a.disc.cx, b.disc.cx); o.disc.cy = n(a.disc.cy, b.disc.cy); o.disc.a = n(a.disc.a, b.disc.a); o.disc.b = n(a.disc.b, b.disc.b); o.disc.d = n(a.disc.d, b.disc.d); o.disc.k = n(a.disc.k, b.disc.k)
        if let x = a.arm, let y = b.arm { o.arm = p(x, y) }; if let x = a.light, let y = b.light { o.light = p(x, y) }
        o.sleeve = zip(a.sleeve, b.sleeve).map(p); if !a.shelf.isEmpty { o.shelf = b.shelf.enumerated().map { i, q in zip(a.shelf[min(i, a.shelf.count - 1)], q).map(p) } }
        if let x = a.lyrics, let y = b.lyrics { o.lyrics = CGRect(x: n(x.minX, y.minX), y: n(x.minY, y.minY), width: n(x.width, y.width), height: n(x.height, y.height)) }; return o
    }
}
