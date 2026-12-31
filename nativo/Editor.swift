import AppKit
import UniformTypeIdentifiers

// MARK: - Editor de temas: a sala de verdade à esquerda, com as marcas por cima, e um passo de cada vez à direita

final class Studio: NSObject, NSWindowDelegate, NSTextFieldDelegate, NSTextViewDelegate {
    static var open: Studio?
    static let draft = "rascunho"
    /// Salvou e quer usar: o app troca o tema da sala.
    static var use: (String) -> Void = { _ in }

    let win: NSWindow, stage = SceneView(frame: CGRect(x: 0, y: 0, width: 800, height: 450))
    private let marks = Marks(), floor = Floor(), side = NSScrollView(), page = Floor(), empty = words("", 17, .medium, 0.7), note = words("", 12, .medium, 0.9)
    var pack: Pack, tall = false
    var part = Part.record { didSet { if part != oldValue { drawing = nil; marks.pick = nil; marks.needsDisplay = true; fill() } } }
    /// As imagens que ainda não foram para o disco.
    private var fresh: [String: Data] = [:], order = Order(), step = 0, dirty = false, watch: Watch?, looked = ""
    /// A perspectiva ainda é a que o app calculou: ela segue o contorno.
    private var guessed = Set<Bool>()
    /// Pontos do contorno que está sendo desenhado.
    var drawing: [CGPoint]?
    private var past: [Pack] = [], future: [Pack] = []

    /// Sem tema, começa do zero.
    static func show(_ p: Pack? = nil) {
        if let s = open { if p == nil || !s.leave() { return s.win.makeKeyAndOrderFront(nil) } else { s.win.close() } }
        let s = Studio(p ?? Pack()); open = s; s.win.center(); s.win.makeKeyAndOrderFront(nil); NSApp.activate(ignoringOtherApps: true)
    }
    init(_ p: Pack) {
        pack = p; if pack.id.isEmpty { pack.id = Studio.draft }
        win = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 1240, height: 760), styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        super.init()
        win.title = tr("Editor de temas"); win.isReleasedWhenClosed = false; win.delegate = self; win.minSize = CGSize(width: 900, height: 560); win.appearance = NSAppearance(named: .darkAqua); win.titlebarAppearsTransparent = true; win.backgroundColor = NSColor(srgbRed: 0.09, green: 0.08, blue: 0.075, alpha: 1)
        let root = Floor(); win.contentView = root; root.act = { [weak self] in self?.place() }
        stage.demo = true; marks.studio = self; floor.addSubview(stage); floor.addSubview(marks); floor.addSubview(empty); empty.alignment = .center
        side.documentView = page; side.drawsBackground = false; side.hasVerticalScroller = true; side.scrollerStyle = .overlay; side.automaticallyAdjustsContentInsets = false
        note.lineBreakMode = .byWordWrapping; note.maximumNumberOfLines = 4
        for v in [floor, side, note] as [NSView] { root.addSubview(v) }
        floor.drop = { [weak self] in self?.take($0) }; floor.registerForDraggedTypes([.fileURL, .png, .tiff])
        tall = pack.wide == nil && pack.tall != nil; load(); follow(); step = pack.wide == nil && pack.tall == nil ? 0 : 1; place(); fill(); stageUp(keep: false)
        stage.update(["status": "track", "playing": true, "key": "editor", "title": tr("Nome da música"), "artist": tr("Artista"), "album": tr("Álbum"), "duration": 3_600_000, "position": 1_200_000, "art": "amostra:0", "app": ""])
        stage.setShelf((1...8).map { ["title": "\($0)", "artist": "", "album": "\($0)", "art": "amostra:\($0)", "uri": ""] }); stage.sample(Craft.lyrics)
    }

    // MARK: Tema aberto

    var now: Layout? { get { tall ? pack.tall : pack.wide } set { if tall { pack.tall = newValue } else { pack.wide = newValue } } }
    private func load() { pack.pics = [:]; for l in [pack.wide, pack.tall].compactMap({ $0 }) { if let d = fresh[l.image], let s = CGImageSourceCreateWithData(d as CFData, nil) { pack.pics[l.image] = decode(s, max: 3840) } else if let u = pack.home { pack.pics[l.image] = Picture.open(u.appendingPathComponent(l.image)) } } }
    /// A pasta mudou por fora: outra foto salva por cima, ou o theme.json mexido à mão. O que a pessoa está editando aqui fica.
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
    /// Leva o tema para a sala do editor. `keep`: só as peças andaram.
    private var waiting: Bool?
    func stageUp(keep: Bool) {
        marks.needsDisplay = true; if waiting != nil { waiting = waiting! && keep; return }
        waiting = keep
        DispatchQueue.main.async { [weak self] in
            guard let self, let keep = waiting else { return }; waiting = nil; draw(keep: keep)
        }
    }
    private func draw(keep: Bool) {
        let none = now == nil || pack.pics[now!.image] == nil; stage.isHidden = none; marks.isHidden = none; empty.isHidden = !none; guard !none else { return }
        var p = pack; p.id = Studio.draft; Craft.draft = Theme(p)
        stage.configure(scene: "tema:" + Studio.draft, choice: "", crackle: false, full: true, displays: []); stage.refresh(keep: keep)
    }
    /// Uma mudança que dá para desfazer.
    func change(keep: Bool = true, refill: Bool = false, _ f: (Studio) -> Void) { remember(); f(self); dirty = true; win.isDocumentEdited = true; if refill { fill() }; stageUp(keep: keep) }
    func remember() { past.append(pack); if past.count > 80 { past.removeFirst() }; future = [] }
    /// Um clique que não mexeu em nada não gasta um desfazer.
    func forget() { if let p = past.last, p.wide == pack.wide, p.tall == pack.tall { past.removeLast() } }
    func undo(_ back: Bool) {
        guard let p = back ? past.popLast() : future.popLast() else { return }
        if back { future.append(pack) } else { past.append(pack) }
        pack = p; dirty = true; if now == nil { tall.toggle() }; marks.pick = nil; drawing = nil; place(); fill(); stageUp(keep: false)
    }
    /// Uma peça mexida nas marcas: só vale se o tema continuar válido.
    func edit(_ l: Layout, record: Bool = false, pin: Bool = false) {
        var l = l; if record { l.disc.pin = nil; if pin { guessed.remove(tall) } }
        if record || part == .cover { l.crop() }
        guard l.sane else { return }; now = l; dirty = true; win.isDocumentEdited = true; stageUp(keep: true)
    }
    func disc(_ o: Oval, from d: Disc, k: CGFloat? = nil) -> Disc { Disc(o, k: k ?? (guessed.contains(tall) ? nil : d.k), in: now!.size, painted: d.painted) }

    // MARK: Fotos

    func take(_ d: Data) {
        do {
            let j = try Picture.bring(d); guard let s = CGImageSourceCreateWithData(j as CFData, nil), let z = Picture.size(s), let i = decode(s, max: 3840) else { throw Flaw("Não consegui abrir essa imagem.") }
            guard max(z.width, z.height) / min(z.width, z.height) <= 3.5 else { throw Flaw("Essa foto é comprida demais. Use uma de até três vezes e meia.") }
            remember(); tall = z.height > z.width; let name = tall ? "tall.jpg" : "wide.jpg"; fresh[name] = j; pack.pics[name] = i
            if var l = now, abs(l.H / l.W / (z.height / z.width) - 1) < 0.015 { l.image = name; now = l; say(tr("Foto trocada. As marcas ficaram onde estavam.")) } // outra tentativa da mesma cena
            else {
                var l = Layout.fresh(z); l.sense(i); if !l.sane { l = .fresh(z); l.disc.painted = true; l.post = true; l.blank = false; l.shelfBlank = false }
                now = l; guessed.insert(tall); if pack.wide == nil || pack.tall == nil { dress(i) }
                say(l.disc.painted ? tr("Não vi um toca-discos nesta foto, então o app pinta o disco. Arraste cada peça para o lugar.") : tr("Encontrei o disco e encaixei as peças. Confira cada uma."))
            }
            pack.source = pack.source.isEmpty ? "ai" : pack.source; dirty = true; win.isDocumentEdited = true; step = 1; place(); fill(); stageUp(keep: false)
        } catch { say(error.localizedDescription, bad: true) }
    }
    /// As cores e a hora do dia saem da própria foto.
    private func dress(_ i: CGImage) {
        let p = Palette(cover: i); func n(_ c: NSColor) -> Int { let c = c.usingColorSpace(.sRGB)!; return Int(c.redComponent * 255) << 16 | Int(c.greenComponent * 255) << 8 | Int(c.blueComponent * 255) }
        pack.swatch = [n(p.light), n(p.room)]
        if let s = bitmap(8, 8, { $0.put(i, CGRect(x: 0, y: 0, width: 8, height: 8)) }), let d = s.dataProvider?.data as Data? { pack.mood = d.enumerated().reduce(0) { $1.offset % 4 == 3 ? $0 : $0 + Int($1.element) } / 192 > 128 ? "day" : "night" }
    }
    private func choose() {
        let o = NSOpenPanel(); o.allowedContentTypes = [.image]; o.beginSheetModal(for: win) { [weak self] r in if r == .OK, let u = o.url, let d = try? Data(contentsOf: u) { self?.take(d) } }
    }
    private func start(from t: Theme) {
        remember(); let id = pack.id, name = pack.name; pack = Pack(scene: t, id: id); pack.name = name; pack.author = ""; pack.license = ""; pack.home = nil
        for n in pack.images { fresh[n] = try? Pack.stock(t)(n) }; load(); guessed = []; tall = false; dirty = true; step = 1; place(); fill(); stageUp(keep: false)
    }

    // MARK: Salvar

    private func bytes(_ n: String) throws -> Data {
        if let d = fresh[n] { return d }
        guard let u = pack.home, let d = try Pack.slurp(u.appendingPathComponent(n), Zip.each, n) else { throw Flaw("Falta a imagem “%@”.", n) }; return d
    }
    /// O tema como vai sair, já lido de volta com as mesmas regras de quem instala.
    private func ready() throws -> Pack {
        win.makeFirstResponder(nil)
        var p = pack; guard p.wide != nil || p.tall != nil else { throw Flaw("Escolha uma foto primeiro.") }
        p.name = p.name.trimmingCharacters(in: .whitespaces); guard !p.name.isEmpty else { step = 2; fill(); throw Flaw("Dê um nome ao tema.") }
        if p.id == Studio.draft { p.id = Craft.id(for: p.name) }; p.wide = p.wide?.tidy; p.tall = p.tall?.tidy
        _ = try Pack(zip: Zip(Zip.pack(p.bundle(bytes)))); return p
    }
    @discardableResult func save(use: Bool) -> Bool {
        do {
            let p = try ready(); var out = p
            if let u = pack.home, u.deletingLastPathComponent().standardizedFileURL != Craft.home.standardizedFileURL { // pasta de trabalho da pessoa: só escreve o que é do tema
                for (n, d) in try p.bundle(bytes) where n == Pack.file || fresh[n] != nil { try d.write(to: u.appendingPathComponent(n), options: .atomic) }
                out = try Pack(folder: u); if use { try Craft.install(u) }
            } else { out = try Craft.save(p, bytes) }
            let pics = pack.pics; pack = out; pack.pics = pics; fresh = [:]; dirty = false; win.isDocumentEdited = false; follow(); fill()
            say(tr("Tema salvo.")); if use { Studio.use("tema:" + out.id) }; return true
        } catch { say(error.localizedDescription, bad: true); return false }
    }
    private func export() {
        do {
            let p = try ready(), s = NSSavePanel(); s.nameFieldStringValue = p.id + "." + Pack.ext; if let t = UTType(filenameExtension: Pack.ext) { s.allowedContentTypes = [t] }
            s.beginSheetModal(for: win) { [weak self] r in guard let self, r == .OK, let u = s.url else { return }; do { try Craft.export(p, to: u, bytes); say(tr("Pronto. Mande esse arquivo para quem quiser usar o tema.")) } catch { say(error.localizedDescription, bad: true) } }
        } catch { say(error.localizedDescription, bad: true) }
    }
    /// Pode sair? Pergunta quando há algo por salvar.
    func leave() -> Bool {
        guard dirty else { return true }
        let a = NSAlert(); a.messageText = tr("Salvar o tema antes de fechar?"); for t in ["Salvar", "Cancelar", "Não salvar"] { a.addButton(withTitle: tr(t)) }
        switch a.runModal() { case .alertFirstButtonReturn: return save(use: false); case .alertThirdButtonReturn: dirty = false; return true; default: return false }
    }
    func windowShouldClose(_ w: NSWindow) -> Bool { leave() }
    func windowWillClose(_ n: Notification) { watch = nil; Craft.draft = nil; win.contentView = nil; Studio.open = nil }

    // MARK: Janela

    private func say(_ t: String, bad: Bool = false) { note.stringValue = t; note.textColor = bad ? NSColor(srgbRed: 1, green: 0.62, blue: 0.5, alpha: 1) : NSColor(white: 1, alpha: 0.8); place() }
    private func place() {
        guard let root = win.contentView else { return }
        let b = root.bounds, w: CGFloat = 348, m: CGFloat = 18
        note.preferredMaxLayoutWidth = w - 2 * m; let h = note.stringValue.isEmpty ? 0 : ceil(note.sizeThatFits(CGSize(width: w - 2 * m, height: 200)).height) + 20
        side.frame = CGRect(x: b.maxX - w, y: 32, width: w, height: b.height - 32 - h); note.frame = CGRect(x: b.maxX - w + m, y: b.maxY - h + 8, width: w - 2 * m, height: max(0, h - 16))
        floor.frame = CGRect(x: m, y: 32, width: b.width - w - m, height: b.height - 32 - m); let f = floor.bounds
        empty.stringValue = tr("Arraste uma foto para cá"); empty.frame = CGRect(x: 0, y: f.midY - 14, width: f.width, height: 28); floor.dashed = now == nil
        guard let l = now else { return }
        let k = min(f.width / l.W, f.height / l.H), r = CGRect(x: ((f.width - l.W * k) / 2).rounded(), y: ((f.height - l.H * k) / 2).rounded(), width: (l.W * k).rounded(), height: (l.H * k).rounded())
        if stage.frame != r { stage.frame = r; marks.frame = r; stage.needsLayout = true; marks.needsDisplay = true }
    }

    // MARK: Painel

    func go(_ n: Int) { step = n; fill() }

    func fill() {
        let at = side.contentView.bounds.origin, w: CGFloat = 348, m: CGFloat = 18, cw = w - 2 * m; page.subviews.forEach { $0.removeFromSuperview() }
        var y: CGFloat = 6
        func add(_ v: NSView, _ gap: CGFloat = 10, x: CGFloat = 0) { v.frame.origin = CGPoint(x: m + x, y: y); page.addSubview(v); y = v.frame.maxY + gap }
        func text(_ s: String, _ size: CGFloat = 12.5, _ a: CGFloat = 0.72, _ gap: CGFloat = 12) { add(words(tr(s), size, .regular, a, wrap: cw), gap) }
        func title(_ s: String) { y += 6; add(words(tr(s), 11, .bold, 0.5), 7) }
        func row(_ l: [NSView], _ gap: CGFloat = 12) { var x = m; let h = l.map(\.frame.height).max() ?? 0; for v in l { v.frame.origin = CGPoint(x: x, y: y + (h - v.frame.height) / 2); page.addSubview(v); x = v.frame.maxX + 8 }; y += h + gap }
        func flip(_ s: String, _ on: Bool, _ act: @escaping (Bool) -> Void) { let t = Toggle(s, on, act), l = words(tr(s), 13, .medium, 0.92, wrap: cw - 60), h = max(26, l.frame.height); l.frame.origin = CGPoint(x: m, y: y + (h - l.frame.height) / 2); t.frame.origin = CGPoint(x: m + cw - 46, y: y + (h - 26) / 2); page.addSubview(l); page.addSubview(t); y += h + 10 }
        func tabs(_ names: [String], _ on: Int, _ act: @escaping (Int) -> Void) { let s = Tabs(names.map { tr($0) }, on, cw, act); add(s, 12) }
        func field(_ hint: String, _ v: String, _ tag: Int) { let f = NSTextField(string: v); f.placeholderString = tr(hint); f.font = .systemFont(ofSize: 13); f.bezelStyle = .roundedBezel; f.tag = tag; f.delegate = self; f.frame.size = CGSize(width: cw, height: 28); f.setAccessibilityLabel(tr(hint)); add(f) }
        func area(_ v: String, _ h: CGFloat, edit: Bool, _ label: String) { let s = NSTextView.scrollableTextView(), t = s.documentView as! NSTextView; s.frame.size = CGSize(width: cw, height: h); s.wantsLayer = true; s.layer?.cornerRadius = 10; s.drawsBackground = true; s.backgroundColor = NSColor(white: 1, alpha: 0.07); t.drawsBackground = false; t.string = v; t.isEditable = edit; t.isRichText = false; t.font = edit ? .systemFont(ofSize: 13) : .systemFont(ofSize: 11); t.textColor = NSColor(white: 1, alpha: edit ? 0.95 : 0.7); t.textContainerInset = CGSize(width: 6, height: 8); t.setAccessibilityLabel(tr(label)); if edit { t.delegate = self } else { said = t }; add(s, 10) }
        func menu(_ l: [(String, String)], _ on: String, _ act: @escaping (String) -> Void) { add(Pick(l.map { (tr($0.0), $0.1) }, on, cw, act), 10) }

        tabs(["1. Foto", "2. Peças", "3. Pronto"], step) { [weak self] in guard let self else { return }; step = $0; side.contentView.scroll(to: .zero); fill() }
        if pack.wide != nil, pack.tall != nil { tabs(["Deitada", "Em pé"], tall ? 1 : 0) { [weak self] in guard let self else { return }; tall = $0 == 1; marks.pick = nil; drawing = nil; place(); fill(); stageUp(keep: false) } }
        switch step {
        case 0:
            text("Traga a foto de qualquer lugar. Ela pode já ter um toca-discos e capas em branco, ou não ter nada disso: o que faltar o app pinta.")
            row([GlassButton("Escolher foto", icon: "photo", main: true, size: 12.5) { [weak self] in self?.choose() }])
            menu([("Partir de uma cena do Discko", "")] + ["manha", "noite", "chuva"].map { (Theme.of($0).title, $0) }, "") { [weak self] in if !$0.isEmpty { self?.start(from: Theme.of($0)) } }
            text("Para janelas em pé, traga também uma foto em pé. Sem ela, o app recorta a deitada.", 11.5, 0.55)
            title("GERAR COM IA"); text("Descreva o lugar. O pedido completo sai pronto para colar na ferramenta de imagem que você usa.")
            area(order.idea, 74, edit: true, "Sua ideia"); tabs(["Deitada", "Em pé"], order.tall ? 1 : 0) { [weak self] in self?.order.tall = $0 == 1; self?.fill() }
            for p in Part.allCases where !p.needed { flip(p.title, order.parts.contains(p)) { [weak self] on in if on { self?.order.parts.insert(p) } else { self?.order.parts.remove(p) }; self?.retell() } }
            flip("Vou anexar o molde", order.guide) { [weak self] in self?.order.guide = $0; self?.retell() }
            text("O molde é um desenho com cada peça no lugar certo. Anexado ao pedido, a foto já sai quase encaixada.", 11.5, 0.55)
            area(order.text, 150, edit: false, "Pedido")
            row([GlassButton("Copiar pedido", icon: "doc.on.doc", main: true, size: 12.5) { [weak self] in guard let self else { return }; copy(order.text) }, GlassButton("Salvar molde", size: 12.5) { [weak self] in self?.mold() }])
        case 1:
            guard let l = now else { text("Escolha uma foto primeiro."); break }
            for p in Part.allCases {
                let on = has(p, l), r = PartRow(p, on: on, picked: p == part, width: cw, pick: { [weak self] in self?.part = p }, flip: p.needed || p == .front ? nil : { [weak self] in self?.put(p, $0) }); add(r, p == part ? 8 : 4)
                guard p == part else { continue }
                text(p.help, 12, 0.72, 8)
                switch p {
                case .record: flip("A foto já tem um vinil", !l.disc.painted) { [weak self] v in self?.change { $0.now?.disc.painted = !v } }; if !l.disc.painted { snap(row: row) }
                case .arm: if on { flip("A foto já tem a base do braço", !l.post) { [weak self] v in self?.change { $0.now?.post = !v } } }
                case .cover: flip("Há um papel branco aqui", l.blank) { [weak self] v in self?.change(keep: false) { $0.now?.blank = v } }; if l.blank { snap(row: row) }
                case .shelf: if on {
                    row([words(tr("Discos: %@", l.shelf.count), 13, .medium, 0.92), GlassButton("−", size: 12) { [weak self] in self?.count(-1) }, GlassButton("+", size: 12) { [weak self] in self?.count(1) }], 8)
                    flip("Há papéis brancos aqui", l.shelfBlank) { [weak self] v in self?.change(keep: false) { $0.now?.shelfBlank = v } }; if l.shelfBlank { snap(row: row) }
                    flip("Capas flutuando", l.float) { [weak self] v in self?.change(keep: false) { $0.now?.float = v } } }
                case .front: row([GlassButton(drawing == nil ? "Desenhar contorno" : "Cancelar", size: 12) { [weak self] in guard let self else { return }; drawing = drawing == nil ? [] : nil; marks.needsDisplay = true; fill() }] + (l.front.isEmpty ? [] : [GlassButton("Apagar", size: 12) { [weak self] in self?.change(refill: true) { $0.now?.front = [] } }]), 8)
                default: break
                }
                if p != .front { row([GlassButton("Copiar pedido para consertar", icon: "doc.on.doc", size: 11.5) { [weak self] in self?.copy(Order.fix(p)) }], 14) }
            }
            title("CLIMA"); let moods = ["day", "night", "rain"], air = ["none", "leaves", "rain"]
            tabs(["Dia", "Noite", "Chuva"], moods.firstIndex(of: pack.mood) ?? 1) { [weak self] i in self?.change(keep: false) { $0.pack.mood = moods[i] } }
            text("O dia, a noite e a chuva mudam a luz sobre as capas, o disco e o braço.", 11.5, 0.55, 8)
            tabs(["Parado", "Folhas", "Gotas"], air.firstIndex(of: pack.weather) ?? 0) { [weak self] i in self?.change { $0.pack.weather = air[i] } }
            let well = Well(hex(pack.light ?? 0xffa145)) { [weak self] c in guard let self else { return }; pack.light = c; dirty = true; stageUp(keep: true) }; row([words(tr("Cor da luz"), 13, .medium, 0.92), well])
        default:
            text("Um tema é só uma foto e as posições das peças. Quem instala não recebe nenhum programa junto.")
            field("Nome do tema", pack.name, 1); field("Seu nome ou apelido", pack.author, 2); field("Seu site (https://…)", pack.link, 3)
            title("COMO A FOTO FOI FEITA"); menu([("Gerada por IA", "ai"), ("Fotografia minha", "photo"), ("Desenho", "drawing"), ("Imagem 3D", "3d"), ("Mistura", "mixed")], pack.source) { [weak self] in self?.pack.source = $0; self?.dirty = true }
            title("LICENÇA"); menu([("Livre, sem crédito (CC0)", "CC0-1.0"), ("Livre, com crédito (CC BY)", "CC-BY-4.0"), ("Com crédito, sem uso comercial (CC BY-NC)", "CC-BY-NC-4.0"), ("Só para mim", "")] + (["", "CC0-1.0", "CC-BY-4.0", "CC-BY-NC-4.0"].contains(pack.license) ? [] : [(pack.license, pack.license)]), pack.license) { [weak self] in self?.pack.license = $0; self?.dirty = true }
            text("Use só imagens que você pode compartilhar. Personagens, marcas e fotos de outras pessoas não entram na galeria.", 11.5, 0.55)
            row([GlassButton("Salvar e usar", icon: "checkmark", main: true, size: 12.5) { [weak self] in self?.save(use: true) }, GlassButton("Exportar", icon: "square.and.arrow.up", size: 12.5) { [weak self] in self?.export() }])
        }
        page.frame = CGRect(x: 0, y: 0, width: w, height: y + 10); side.contentView.scroll(to: at); side.reflectScrolledClipView(side.contentView)
    }
    private weak var said: NSTextView?
    private func retell() { said?.string = order.text }
    func textDidChange(_ n: Notification) { if let t = n.object as? NSTextView { order.idea = String(t.string.prefix(1500)); retell() } }
    func controlTextDidChange(_ n: Notification) {
        guard let f = n.object as? NSTextField else { return }; let s = f.stringValue; dirty = true
        switch f.tag { case 1: pack.name = String(s.prefix(60)); case 2: pack.author = String(s.prefix(80)); default: pack.link = String(s.prefix(200)) }
    }
    private func copy(_ t: String) { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(t, forType: .string); say(tr("Pedido copiado. Cole na ferramenta de imagem.")) }
    private func mold() {
        let s = NSSavePanel(), t = order.tall; s.nameFieldStringValue = t ? "discko-tall.png" : "discko-wide.png"; s.allowedContentTypes = [.png]
        s.beginSheetModal(for: win) { r in if r == .OK, let u = s.url, let i = Guide.image(tall: t) { try? NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:])?.write(to: u) } }
    }

    // MARK: Peças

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
        if d < 0 { guard l.shelf.count > 1 else { return }; l.shelf.removeLast() } else {
            guard l.shelf.count < 8, let last = l.shelf.last else { return }
            let b = Quad.box(last), gap = l.shelf.count > 1 ? b.minX - Quad.box(l.shelf[l.shelf.count - 2]).minX : b.width * 1.12; var dx = gap, dy: CGFloat = 0
            if b.maxX + dx > l.W { dx = Quad.box(l.shelf[0]).minX - b.minX; dy = b.height * 1.15 } // não cabe do lado: começa outra fileira
            l.shelf.append(last.map { CGPoint(x: $0.x + dx, y: $0.y + dy) })
        }
        guard l.sane else { return }; change(refill: true) { $0.now = l }
    }
    private func snap(row: ([NSView], CGFloat) -> Void) { row([GlassButton("Encaixar sozinho", icon: "wand.and.stars", size: 12) { [weak self] in self?.snap() }], 8) }
    func snap() {
        guard var l = now, let i = pack.pics[l.image], let s = Sense(i, l) else { return }; let was = l
        switch part {
        case .record: l.fit(s); l.disc.pin = nil; l.crop()
        case .cover: if let q = s.snap(l.sleeve) { l.sleeve = q; l.crop() }
        case .shelf: l.shelf = l.shelf.map { s.snap($0) ?? $0 }
        default: return
        }
        guard l != was, l.sane else { return say(tr("Não achei a borda na foto. Chegue mais perto com as alças e tente de novo."), bad: true) }
        if part == .record { guessed.remove(tall) }; change(refill: false) { $0.now = l }; say(tr("Encaixado. Confira de perto e ajuste se precisar."))
    }
}

// MARK: - Marcas por cima da sala

/// Alças de cada peça. As contas são em pixels do tema.
final class Marks: NSView {
    weak var studio: Studio?
    struct Grip: Equatable { let part: Part, n, i: Int }
    var pick: Grip?
    private var from: (p: CGPoint, l: Layout, body: Part?, n: Int)?, over = CGPoint.zero, bare = false
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    init() { super.init(frame: .zero); wantsLayer = true; addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: nil)); setAccessibilityElement(true); setAccessibilityRole(.group); setAccessibilityLabel(tr("Peças do tema")) }
    required init?(coder: NSCoder) { nil }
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
        guard let s = studio, let l = s.now, !bare, let c = NSGraphicsContext.current?.cgContext else { return }
        func line(_ q: [CGPoint], _ color: NSColor, _ w: CGFloat, close: Bool = true) {
            let p = CGMutablePath(); p.addLines(between: q.map(view)); if close { p.closeSubpath() }
            c.addPath(p); c.setStrokeColor(rgba(0, 0, 0, 0.45)); c.setLineWidth(w + 2); c.strokePath(); c.addPath(p); c.setStrokeColor(color.cgColor); c.setLineWidth(w); c.strokePath()
        }
        for p in Part.allCases.filter({ $0 != s.part }) + [s.part] {
            let on = p == s.part, all = shapes(p, l), color = p.color.withAlphaComponent(on ? 1 : 0.55)
            for q in all { if on, p != .record { c.addLines(between: q.map(view)); c.closePath(); c.setFillColor(p.color.withAlphaComponent(0.1).cgColor); c.fillPath() }; line(q, color, on ? 2 : 1) }
            if on, p == .record { // o selo e a cruz ajudam a ver se a perspectiva bate
                let d = l.disc; c.setLineDash(phase: 0, lengths: [4, 4]); line((0..<60).map { let t = CGFloat($0) / 30 * .pi; return d.at(0.345 * cos(t), 0.345 * sin(t)) }, color.withAlphaComponent(0.8), 1)
                line([d.at(-1, 0), d.at(1, 0)], color.withAlphaComponent(0.6), 1, close: false); line([d.at(0, -1), d.at(0, 1)], color.withAlphaComponent(0.6), 1, close: false); c.setLineDash(phase: 0, lengths: [])
            }
            if let q = all.first {
                let b = Quad.box(q.map(view)), t = NSAttributedString(string: tr(p.title), attributes: [.font: NSFont.systemFont(ofSize: 11, weight: .semibold), .foregroundColor: NSColor.black.withAlphaComponent(0.85)]), z = t.size()
                let r = CGRect(x: min(max(2, b.minX), bounds.maxX - z.width - 14), y: b.minY > 22 ? b.minY - 21 : min(b.minY + 5, bounds.maxY - 18), width: z.width + 12, height: 17)
                c.addPath(CGPath(roundedRect: r, cornerWidth: 8, cornerHeight: 8, transform: nil)); c.setFillColor(p.color.withAlphaComponent(on ? 1 : 0.6).cgColor); c.fillPath(); t.draw(at: CGPoint(x: r.minX + 6, y: r.minY + 1.5))
            }
            guard on else { continue }
            for (g, at) in grips(p, l) {
                let v = view(at), r: CGFloat = g == pick ? 7.5 : 6, e = CGRect(x: v.x - r, y: v.y - r, width: 2 * r, height: 2 * r)
                c.setFillColor(rgba(255, 255, 255)); c.setStrokeColor(p.color.cgColor); c.setLineWidth(g == pick ? 3.5 : 2.5); c.setShadow(offset: .zero, blur: 4, color: rgba(0, 0, 0, 0.6)); c.fillEllipse(in: e); c.setShadow(offset: .zero, blur: 0, color: nil); c.strokeEllipse(in: e)
            }
        }
        if let d = s.drawing {
            if !d.isEmpty { line(d + [over], Part.front.color, 2, close: false) }
            for (i, p) in d.enumerated() { let v = view(p), r: CGFloat = i == 0 ? 7 : 4; c.setFillColor(i == 0 ? Part.front.color.cgColor : rgba(255, 255, 255)); c.fillEllipse(in: CGRect(x: v.x - r, y: v.y - r, width: 2 * r, height: 2 * r)) }
        }
    }

    // MARK: Mouse e teclado

    private func near(_ p: CGPoint, _ l: Layout, _ part: Part, _ r: CGFloat) -> Grip? { grips(part, l).map { ($0.0, hypot($0.1.x - p.x, $0.1.y - p.y) * k) }.filter { $0.1 < r }.min { $0.1 < $1.1 }?.0 }
    private func hit(_ p: CGPoint, _ l: Layout, _ s: Studio) -> (Grip?, Part, Int)? {
        if let g = near(p, l, s.part, 14) { return (g, s.part, g.n) }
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
        s.part = part; pick = g; s.remember(); from = (p, l, g == nil ? part : nil, n); needsDisplay = true
    }
    override func mouseDragged(with e: NSEvent) { guard let f = from else { return }; let p = photo(e); NSCursor.closedHand.set(); move(f.l, CGPoint(x: p.x - f.p.x, y: p.y - f.p.y), body: f.body, n: f.n, square: e.modifierFlags.contains(.shift)) }
    override func mouseUp(with e: NSEvent) { if from != nil { studio?.forget() }; from = nil; cursor(e) }
    override func mouseMoved(with e: NSEvent) { over = photo(e); if studio?.drawing != nil { needsDisplay = true }; cursor(e) }
    override func mouseExited(with e: NSEvent) { NSCursor.arrow.set() }
    private func cursor(_ e: NSEvent) { guard let s = studio, let l = s.now else { return }; (s.drawing != nil ? NSCursor.crosshair : hit(photo(e), l, s) != nil ? .openHand : .arrow).set() }

    /// Tudo parte de como estava no começo do arrasto: nada se acumula.
    private func move(_ was: Layout, _ d: CGPoint, body: Part?, n: Int, square: Bool = false) {
        guard let s = studio else { return }; var l = was; func go(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x + d.x, y: p.y + d.y) }
        if let body {
            switch body {
            case .light: l.light = was.light.map(go)
            case .arm: l.arm = was.arm.map { was.disc.pull(go($0)) }
            case .record: var o = was.disc.oval; o.c = go(o.c); l.turn(s.disc(o, from: was.disc))
            case .cover: l.sleeve = was.sleeve.map(go)
            case .shelf: if square { l.shelf[n] = was.shelf[n].map(go) } else { l.shelf = was.shelf.map { $0.map(go) } } // Shift leva só um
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
        case .record: // cada lado anda sozinho e o oposto fica preso, como quem veste a borda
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
        if e.charactersIgnoringModifiers == " " { if !e.isARepeat { bare = true; needsDisplay = true }; return } // espaço: ver sem as marcas
        super.keyDown(with: e)
    }
    override func keyUp(with e: NSEvent) { if bare { bare = false; needsDisplay = true } }
    override func performKeyEquivalent(with e: NSEvent) -> Bool {
        guard e.modifierFlags.contains(.command), !(window?.firstResponder is NSTextView) else { return super.performKeyEquivalent(with: e) }
        switch e.charactersIgnoringModifiers?.lowercased() { case "z": studio?.undo(!e.modifierFlags.contains(.shift)); return true; case "s": studio?.save(use: false); return true; default: return super.performKeyEquivalent(with: e) }
    }
}

// MARK: - Peças do painel

/// Área com a origem em cima, que também recebe fotos arrastadas.
final class Floor: NSView {
    var act: (() -> Void)?, drop: ((Data) -> Void)?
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
        hot = false; let b = s.draggingPasteboard
        if let u = (b.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL])?.first, let d = try? Data(contentsOf: u, options: .mappedIfSafe) { drop?(d); return true }
        if let d = b.data(forType: .png) ?? b.data(forType: .tiff) { drop?(d); return true }; return false
    }
}

private final class Tabs: NSSegmentedControl {
    private var act: (Int) -> Void = { _ in }
    convenience init(_ l: [String], _ on: Int, _ w: CGFloat, _ act: @escaping (Int) -> Void) {
        self.init(labels: l, trackingMode: .selectOne, target: nil, action: nil); self.act = act; target = self; action = #selector(fire); selectedSegment = on; segmentDistribution = .fillEqually; controlSize = .large; frame.size = CGSize(width: w, height: 28)
    }
    @objc private func fire() { act(selectedSegment) }
}
private final class Pick: NSPopUpButton {
    private var act: (String) -> Void = { _ in }, ids: [String] = []
    convenience init(_ l: [(String, String)], _ on: String, _ w: CGFloat, _ act: @escaping (String) -> Void) {
        self.init(frame: CGRect(x: 0, y: 0, width: w, height: 28), pullsDown: false); self.act = act; ids = l.map(\.1); for x in l { menu?.addItem(withTitle: x.0, action: nil, keyEquivalent: "") }; selectItem(at: ids.firstIndex(of: on) ?? 0); target = self; action = #selector(fire)
    }
    @objc private func fire() { act(ids[indexOfSelectedItem]) }
}
private final class Well: NSColorWell {
    private var act: (Int) -> Void = { _ in }
    convenience init(_ c: CGColor, _ act: @escaping (Int) -> Void) { self.init(frame: CGRect(x: 0, y: 0, width: 54, height: 26)); self.act = act; color = NSColor(cgColor: c) ?? .white; target = self; action = #selector(fire); setAccessibilityLabel(tr("Cor da luz")) }
    @objc private func fire() { guard let c = color.usingColorSpace(.sRGB) else { return }; func n(_ v: CGFloat) -> Int { Int((max(0, min(1, v)) * 255).rounded()) }; act(n(c.redComponent) << 16 | n(c.greenComponent) << 8 | n(c.blueComponent)) }
}
private final class PartRow: NSView {
    private let pick: () -> Void
    override var isFlipped: Bool { true }
    init(_ p: Part, on: Bool, picked: Bool, width: CGFloat, pick: @escaping () -> Void, flip: ((Bool) -> Void)?) {
        self.pick = pick; super.init(frame: CGRect(x: 0, y: 0, width: width, height: 38)); wantsLayer = true; layer?.cornerRadius = 12; layer?.backgroundColor = rgba(255, 255, 255, picked ? 0.13 : 0.05)
        let i = NSImageView(image: NSImage(systemSymbolName: p.icon, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 14, weight: .semibold)) ?? NSImage()); i.contentTintColor = p.color; i.frame = CGRect(x: 10, y: 8, width: 24, height: 22)
        let t = words(tr(p.title), 13.5, picked ? .semibold : .medium, on || p == .front ? 0.95 : 0.5); t.frame.origin = CGPoint(x: 42, y: 11); addSubview(i); addSubview(t)
        if let flip { let g = Toggle(p.title, on, flip); g.frame.origin = CGPoint(x: width - 56, y: 6); addSubview(g) }
        setAccessibilityElement(true); setAccessibilityRole(.button); setAccessibilityLabel(tr(p.title))
    }
    required init?(coder: NSCoder) { nil }
    override func hitTest(_ p: NSPoint) -> NSView? { let v = super.hitTest(p); return v is Toggle ? v : v == nil ? nil : self }
    override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) {}
    override func mouseUp(with e: NSEvent) { pick() }
    override func accessibilityPerformPress() -> Bool { pick(); return true }
}
