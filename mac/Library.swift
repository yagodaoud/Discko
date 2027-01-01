import AppKit

// MARK: - Library: queue, playlists with folders and search in a glass panel, with the room showing beside it

final class Library: NSView, NSTableViewDataSource, NSTableViewDelegate, NSTextFieldDelegate {
    static let width: CGFloat = 348
    enum Row { case head(String), hero(Info), ghost(Int), note(String, String?, () -> Void), folder(id: String, name: String, count: Int, depth: Int, open: Bool), item(Info, depth: Int), action(String, icon: String, () -> Void) }
    struct Actions {
        var pick: (Info) -> Void, find: (String, String) -> Void, close: () -> Void, turned: (String) -> Void, connect: (Bool) -> Void, busy: () -> Void
        /// Tracks of a playlist, album or artist, from a given position.
        var tracks: (Info, Int, @escaping (Fetch) -> Void) -> Void
        /// Only with the account connected.
        var remote: ((String, @escaping ([Info]?) -> Void) -> Void)?, enqueue: ((Info) -> Void)?
    }
    private let glass = pane(28, tint: NSColor(srgbRed: 0.09, green: 0.075, blue: 0.065, alpha: 0.55)), covers: Covers
    private let title = words(tr("Biblioteca"), 22, .bold), box = Flat(), lens = NSImageView(image: NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil) ?? NSImage())
    private let field = NSTextField(string: ""), strip = Strip(), row = Flat(), scroll = NSScrollView(), table = NSTableView(), empty = words("", 14, .medium, 0.7, wrap: 270)
    /// Playlist, album or artist open inside the panel.
    private struct Page { let item: Info, at: CGFloat, from: String; var rows: [Info] = [], total = 0, next: Int?, state = "lendo", born = CACurrentMediaTime() }
    private var pages: [Page] = [], holding = false, order = UserDefaults.standard.stringArray(forKey: "abas") ?? []
    var inside: Bool { !pages.isEmpty }
    private var prev: IconButton!, shut: IconButton!, clear: IconButton!, link: GlassButton?
    private(set) var tab: String
    var act: Actions { didSet { refill() } }
    /// A source that isn't Spotify (Apple Music, YouTube Music): no Spotify queue or collections.
    private var otherApp: String?
    private var nonSpotify: Bool { otherApp != nil }
    private var crates: [Crate] = [], line: [Info] = [], now: Info?, sig = ""
    private var rows: [Row] = [], query = "", kind = "", found: [Info] = [], wait = false, lost = false, later: DispatchWorkItem?
    /// Height that shows the whole list, with no slack below. While searching it stays at the maximum, so it doesn't jump at every letter.
    var fits: CGFloat { inside ? 80 + rows.indices.reduce(0) { $0 + tableView(table, heightOfRow: $1) } : !query.isEmpty ? .infinity : rows.isEmpty ? 380 : 172 + rows.indices.reduce(0) { $0 + tableView(table, heightOfRow: $1) } }
    var resized: () -> Void = {}
    private var folders = Set(UserDefaults.standard.stringArray(forKey: "pastas") ?? [])
    override var isFlipped: Bool { true }

    init(covers: Covers, tab: String, act: Actions) {
        self.covers = covers; self.tab = tab; self.act = act
        super.init(frame: CGRect(x: 0, y: 0, width: Self.width, height: 600)); wantsLayer = true; appearance = NSAppearance(named: .darkAqua)
        shut = IconButton("xmark", "Fechar", size: 12) { [weak self] in self?.act.close() }; shut.lit = true
        clear = IconButton("xmark.circle.fill", "Limpar a busca", size: 13) { [weak self] in self?.type("") }; clear.base = NSColor(white: 1, alpha: 0.5); clear.isHidden = true
        prev = IconButton("chevron.left", "Voltar", size: 13) { [weak self] in self?.back() }; prev.lit = true; prev.isHidden = true
        box.wantsLayer = true; box.layer?.backgroundColor = rgba(255, 255, 255, 0.1); box.layer?.cornerRadius = 18
        lens.contentTintColor = NSColor(white: 1, alpha: 0.6)
        field.isBordered = false; field.drawsBackground = false; field.focusRingType = .none; field.font = .systemFont(ofSize: 14); field.textColor = .white; field.delegate = self; field.cell?.usesSingleLineMode = true; field.cell?.isScrollable = true
        field.placeholderAttributedString = NSAttributedString(string: tr("Buscar ou colar um link"), attributes: [.font: NSFont.systemFont(ofSize: 14), .foregroundColor: NSColor(white: 1, alpha: 0.5)])
        for v in [lens, field, clear!] as [NSView] { box.addSubview(v) }
        strip.documentView = row; strip.drawsBackground = false; strip.horizontalScrollElasticity = .allowed; strip.verticalScrollElasticity = .none; strip.automaticallyAdjustsContentInsets = false
        let c = NSTableColumn(identifier: .init("c")); c.resizingMask = .autoresizingMask; table.addTableColumn(c); table.headerView = nil; table.style = .plain; table.backgroundColor = .clear; table.selectionHighlightStyle = .none; table.intercellSpacing = .zero; table.focusRingType = .none; table.refusesFirstResponder = true
        table.dataSource = self; table.delegate = self
        scroll.documentView = table; scroll.drawsBackground = false; scroll.hasVerticalScroller = false; scroll.automaticallyAdjustsContentInsets = false; scroll.contentInsets = NSEdgeInsets(top: 0, left: 0, bottom: 14, right: 0); scroll.wantsLayer = true; scroll.layer?.cornerRadius = 20; scroll.layer?.masksToBounds = true
        empty.alignment = .center
        for v in [glass, title, prev!, shut!, box, strip, scroll, empty] as [NSView] { addSubview(v) }
        refill()
    }
    required init?(coder: NSCoder) { nil }

    override func layout() {
        super.layout(); let w = bounds.width, m: CGFloat = 16
        glass.frame = bounds; title.sizeToFit(); title.frame.size.width = min(title.frame.width, w - 120); title.frame.origin = inside ? CGPoint(x: m + 40, y: 26) : CGPoint(x: m + 4, y: 20); prev.frame = CGRect(x: m, y: 20, width: 30, height: 30); shut.frame = CGRect(x: w - m - 30, y: 20, width: 30, height: 30)
        box.frame = CGRect(x: m, y: 62, width: w - 2 * m, height: 36); lens.frame = CGRect(x: 12, y: 9, width: 18, height: 18); field.frame = CGRect(x: 36, y: 9, width: box.frame.width - 72, height: 19); clear.frame = CGRect(x: box.frame.width - 34, y: 4, width: 28, height: 28)
        strip.frame = CGRect(x: m, y: 110, width: w - 2 * m, height: 30); let top: CGFloat = inside ? 58 : 150; scroll.frame = CGRect(x: 8, y: top, width: w - 16, height: max(0, bounds.height - top - 8))
        table.tableColumns[0].width = scroll.frame.width; settle()
    }
    private func settle() {
        empty.frame.size = empty.sizeThatFits(NSSize(width: 270, height: 200)); empty.frame.size.width = 270
        empty.frame.origin = CGPoint(x: (bounds.width - 270) / 2, y: 150 + max(20, (bounds.height - 150) * 0.3)); link?.frame.origin = CGPoint(x: (bounds.width - (link?.frame.width ?? 0)) / 2, y: empty.frame.maxY + 16)
    }
    override func mouseDown(with e: NSEvent) {}
    override func scrollWheel(with e: NSEvent) {}
    func focus() { window?.makeFirstResponder(field); field.currentEditor()?.selectAll(nil) }
    /// Someone is typing or left a search in place.
    var searching: Bool { field.currentEditor() != nil || !query.isEmpty }

    // MARK: Content

    /// Only rebuilds when something visible changed, so the scroll position isn't lost.
    func show(_ c: [Crate], line l: [Info], now n: Info?, otherApp o: String?) {
        let s = "\(o ?? "")|\(c.map { "\($0.id)\($0.items.count)\($0.items.first?["uri"] ?? "")\($0.order.count)" })|\(l.map { $0["uri"] as? String ?? "" })|\(n?["title"] ?? "")\(n?["art"] ?? "")"
        guard s != sig else { return }
        sig = s; crates = c.filter { $0.id != "fila" }; line = l; now = n; otherApp = o
        if !tabs.contains(where: { $0.0 == tab }) { tab = tabs.first?.0 ?? "recentes" }
        refill(top: false)
    }
    /// In the order the person arranged; a new collection goes to the end.
    private var tabs: [(String, String)] {
        let l = (nonSpotify ? [] : [("fila", tr("Fila"))]) + crates.map { ($0.id, tr($0.title)) }
        return l.enumerated().sorted { a, b in (order.firstIndex(of: a.element.0) ?? 100 + a.offset) < (order.firstIndex(of: b.element.0) ?? 100 + b.offset) }.map(\.element)
    }

    private func build() -> [Row] {
        if let p = pages.last { return [.hero(p.item)] + p.rows.map { .item($0, depth: 0) } + tail(p) }
        if !query.isEmpty { return results() }
        if tab == "fila" { return line.isEmpty ? [] : (now.map { [.head("Tocando agora"), .item($0, depth: 0)] } ?? []) + [.head("A seguir")] + line.map { .item($0, depth: 0) } }
        guard let c = crates.first(where: { $0.id == tab }) else { return [] }
        guard c.order.contains(where: { $0["folder"] != nil }) else { return c.items.map { .item($0, depth: 0) } }
        // a closed folder hides what's inside, other folders included
        var out: [Row] = [], path: [Bool] = []
        for (i, x) in c.order.enumerated() {
            if x["end"] != nil { _ = path.popLast(); continue }
            let seen = path.allSatisfy { $0 }
            if let name = x["folder"] as? String {
                let id = x["id"] as? String ?? "", open = folders.contains(id); var deep = 0, n = 0
                for y in c.order[(i + 1)...] { if y["end"] != nil { if deep == 0 { break }; deep -= 1 } else if y["folder"] != nil { deep += 1 } else { n += 1 } }
                if seen { out.append(.folder(id: id, name: name, count: n, depth: path.count, open: open)) }; path.append(open)
            } else if seen { out.append(.item(x, depth: path.count)) }
        }
        return out
    }
    private func tail(_ p: Page) -> [Row] {
        switch p.state {
        case "lendo": return p.rows.isEmpty ? (0..<expected(p.item)).map { .ghost($0) } : []
        case "entrar" where p.rows.isEmpty: return [.note(act.remote == nil ? "Conecte sua conta do Spotify pra ver as músicas daqui." : "Falta liberar a leitura das suas playlists. É só autorizar de novo no navegador.", act.remote == nil ? "Conectar" : "Liberar") { [weak self] in self?.act.connect(self?.act.remote != nil) }]
        case "alheia" where p.rows.isEmpty: return [.note("O Spotify só mostra as músicas das playlists que são suas. Abra esta uma vez no Spotifast e ela aparece aqui.", nil, {})]
        case "fora" where p.rows.isEmpty: return [.note("O Spotify não respondeu.", "Tentar de novo") { [weak self] in self?.retry(true) }]
        case "pronta": return p.rows.isEmpty ? [.note("Nada por aqui ainda.", nil, {})] : []
        default: return p.next == nil ? [] : [.note(tr("Mostrando %@ de %@.", p.rows.count, p.total), nil, {})]
        }
    }
    /// How many placeholder rows to draw: the playlist's size when already known, so the panel doesn't change height.
    private func expected(_ x: Info) -> Int { let n = (x["artist"] as? String ?? "").split(separator: " "); return n.count == 2 && (n[1].hasPrefix("música") || n[1].hasPrefix("song")) ? min(8, Int(n[0]) ?? 8) : 8 }
    private func results() -> [Row] {
        if let u = spotifyLink(query), !nonSpotify { return [.action("Tocar este link", icon: "link") { [weak self] in self?.act.pick(["uri": u]) }] }
        func flat(_ s: String) -> String { s.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: nil) }
        let parts = flat(query).split(separator: " "), q = query; var seen = Set<String>()
        func fresh(_ i: Info) -> Bool { seen.insert(i["uri"] as? String ?? "").inserted && (kind.isEmpty || sort(i) == kind) }
        let mine = crates.flatMap(\.items).filter { i in let t = flat("\(i["title"] ?? "") \(i["artist"] ?? "")"); return parts.allSatisfy { t.contains($0) } && fresh(i) }.prefix(act.remote == nil ? 200 : 30), far = found.filter(fresh)
        var out: [Row] = mine.isEmpty ? [] : [.head("Na sua biblioteca")] + mine.map { .item($0, depth: 0) }
        if !far.isEmpty { out += [.head("No Spotify")] + far.map { .item($0, depth: 0) } }
        guard act.remote == nil else { return out }
        func go(_ t: String, _ icon: String, _ k: String) -> Row { .action(t, icon: icon) { [weak self] in self?.act.find(q, k) } }
        if let otherApp {
            let head = otherApp == "YouTube Music" ? "No YouTube Music" : "No Música"
            let action = otherApp == "YouTube Music" ? tr("Buscar “%@”", q) : tr("Tocar “%@”", q)
            return out + [.head(head), go(action, "music.note", "track")]
        }
        return out + [.head("Tocar do Spotify"), go(tr("Música “%@”", q), "music.note", "track"), go(tr("Álbum “%@”", q), "square.stack", "album"), go(tr("Artista “%@”", q), "person.fill", "artist"), go(tr("Playlist “%@”", q), "music.note.list", "playlist")]
    }
    private func sort(_ i: Info) -> String { i["kind"] as? String ?? (i["uri"] as? String ?? "").split(separator: ":").dropFirst().first.map(String.init) ?? "" }

    private func refill(top: Bool = true) {
        rows = build(); let page = pages.last
        for v in [box, strip] as [NSView] { v.isHidden = page != nil }; prev.isHidden = page == nil
        title.stringValue = page?.from ?? tr("Biblioteca"); title.font = .systemFont(ofSize: page == nil ? 22 : 14, weight: page == nil ? .bold : .semibold); title.textColor = NSColor(white: 1, alpha: page == nil ? 1 : 0.7); needsLayout = true
        defer { settle(); table.reloadData(); if top { scroll.contentView.scroll(to: .zero); scroll.reflectScrolledClipView(scroll.contentView) }; resized() }
        if page != nil { empty.isHidden = true; link?.removeFromSuperview(); link = nil; return }
        if !holding { pills() }
        clear.isHidden = query.isEmpty; link?.removeFromSuperview(); link = nil
        let searching = !query.isEmpty, queue = !searching && tab == "fila"
        empty.isHidden = !rows.isEmpty
        empty.stringValue = tr(searching ? (wait ? "Procurando…" : lost ? "O Spotify não respondeu. Tente de novo daqui a pouco." : "Nada com esse nome. Confira se escreveu certo.")
            : queue ? (act.remote == nil ? "Conecte sua conta do Spotify pra ver o que vem depois e buscar qualquer música." : "A fila aparece aqui quando tiver música tocando.") : "Nada por aqui ainda. O que você ouvir vai aparecer.")
        if queue, rows.isEmpty, act.remote == nil { let b = GlassButton("Conectar", main: true, size: 13) { [weak self] in self?.act.connect(false) }; link = b; addSubview(b) }
    }
    private func pills() {
        row.subviews.forEach { $0.removeFromSuperview() }; var x: CGFloat = 0, chosen: NSView?
        func pill(_ t: String, _ on: Bool, _ go: @escaping () -> Void) { let b = Pill(t, on: on, go); b.frame.origin = CGPoint(x: x, y: 1); row.addSubview(b); x += b.frame.width + 6; if on { chosen = b } }
        if query.isEmpty { for (id, t) in tabs { pill(t, id == tab) { [weak self] in self?.open(id); self?.act.turned(id) }; (row.subviews.last as? Pill)?.id = id } }
        else if act.remote != nil, spotifyLink(query) == nil { for (t, k) in [("Tudo", ""), ("Músicas", "track"), ("Álbuns", "album"), ("Artistas", "artist"), ("Playlists", "playlist")] { pill(tr(t), k == kind) { [weak self] in self?.kind = k; self?.refill() } } }
        row.frame = CGRect(x: 0, y: 0, width: max(x, 1), height: 30); if let chosen { chosen.scrollToVisible(chosen.bounds.insetBy(dx: -30, dy: 0)) }
        for p in row.subviews.compactMap({ $0 as? Pill }) where !p.id.isEmpty { p.lifted = { [weak self] on in self?.lift(on) }; p.carried = { [weak self, weak p] in if let p { self?.shuffle(p) } } }
    }
    // MARK: Entering a playlist, with the cover growing

    /// The DJ picks on the spot, there is no list to show: the click just plays.
    private func enterable(_ x: Info) -> Bool { !nonSpotify && x["uri"] as? String != DJ.uri && (sort(x) == "playlist" || act.remote != nil && ["album", "artist"].contains(sort(x))) }
    private static let big = CGRect(x: (width - 168) / 2, y: 66, width: 168, height: 168)
    private func enter(_ x: Info, _ cell: Cell) {
        let from = cell.convert(cell.cover, to: self), pic = cell.picture
        pages.append(Page(item: x, at: scroll.contentView.bounds.minY, from: pages.last.map { $0.item["title"] as? String ?? "" } ?? (query.isEmpty ? tabs.first { $0.0 == tab }?.1 ?? tr("Biblioteca") : tr("Busca"))))
        window?.makeFirstResponder(superview); refill(); layoutSubtreeIfNeeded(); fly(pic, x, from, Self.big, sort(x) == "artist"); cascade(0.12, skip: 1); load(); act.busy()
    }
    @discardableResult func back() -> Bool {
        guard let p = pages.popLast() else { return false }
        let hero = table.view(atColumn: 0, row: 0, makeIfNecessary: false) as? Hero, from = hero.map { $0.convert($0.cover, to: self) }, pic = hero?.picture
        refill(top: false); layoutSubtreeIfNeeded(); scroll.contentView.scroll(to: CGPoint(x: 0, y: p.at)); scroll.reflectScrolledClipView(scroll.contentView); table.layoutSubtreeIfNeeded(); act.busy()
        let uri = p.item["uri"] as? String, i = rows.firstIndex { if case .item(let x, _) = $0 { return x["uri"] as? String == uri }; return false }
        if let from, from.maxY > 60, let i, let c = table.view(atColumn: 0, row: i, makeIfNecessary: false) as? Cell { fly(pic, p.item, from, c.convert(c.cover, to: self), sort(p.item) == "artist", landing: c) }
        cascade(0, soft: true); return true
    }
    /// The same cover leaves the row and lands at the top of the page, and goes the other way on return.
    private func fly(_ pic: Any?, _ x: Info, _ from: CGRect, _ to: CGRect, _ round: Bool, landing: Cell? = nil) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion, let l = layer else { return }
        let up = landing == nil, hero = up ? table.view(atColumn: 0, row: 0, makeIfNecessary: true) as? Hero : nil, f = Still()
        f.contents = pic; f.contentsGravity = .resizeAspectFill; f.masksToBounds = true; f.backgroundColor = rgba(60, 54, 52); f.zPosition = 50; f.frame = to; f.cornerRadius = round ? to.width / 2 : up ? 12 : 6; l.addSublayer(f)
        hero?.hide(true); landing?.hide(true)
        if up { covers.thumb(x["art"] as? String ?? "", max: 400) { i, _ in if let i { f.contents = i } } }
        for (k, a, b) in [("position", NSValue(point: CGPoint(x: from.midX, y: from.midY)), NSValue(point: CGPoint(x: to.midX, y: to.midY))), ("bounds", NSValue(rect: CGRect(origin: .zero, size: from.size)), NSValue(rect: CGRect(origin: .zero, size: to.size)))] as [(String, Any, Any)] { spring(f, k, a, b, stiff: 240, damp: 25) }
        let r = CABasicAnimation(keyPath: "cornerRadius"); r.fromValue = round ? from.width / 2 : up ? 6 : 12; r.duration = 0.35; f.add(r, forKey: "r")
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.62) { hero?.hide(false); landing?.hide(false); f.removeFromSuperlayer() }
    }
    /// The rows come in one after another.
    func cascade(_ delay: Double, skip: Int = 0, soft: Bool = false, keep: Int = 0) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        table.layoutSubtreeIfNeeded(); let r = table.rows(in: table.visibleRect); guard r.length > 0 else { return }
        for (n, i) in (r.location..<(r.location + r.length)).filter({ $0 >= keep }).enumerated() {
            guard let v = table.view(atColumn: 0, row: i, makeIfNecessary: false), let l = v.layer else { continue }
            let t = CACurrentMediaTime() + delay + Double(min(n, 14)) * (soft ? 0 : 0.022), o = CABasicAnimation(keyPath: "opacity"); o.fromValue = 0; o.duration = 0.26; o.beginTime = t; o.fillMode = .backwards; l.add(o, forKey: "c.o")
            if i >= skip, !soft { let m = CASpringAnimation(keyPath: "transform.translation.y"); m.fromValue = 18; m.toValue = 0; m.stiffness = 220; m.damping = 24; m.duration = m.settlingDuration; m.beginTime = t; m.fillMode = .backwards; l.add(m, forKey: "c.y") }
        }
    }
    private func load() {
        guard let p = pages.last, let uri = p.item["uri"] as? String else { return }
        let from = p.next ?? 0; pages[pages.count - 1].state = "lendo"
        act.tracks(p.item, from) { [weak self] f in
            guard let self, let n = pages.lastIndex(where: { $0.item["uri"] as? String == uri }), pages[n].state == "lendo" else { return }
            let first = pages[n].rows.isEmpty
            switch f {
            case .rows(let l, let total, let next):
                let album = self.sort(p.item) == "album"
                pages[n].rows += l.enumerated().map { i, x in var x = x; if self.sort(x) == "track" { x["context"] = uri }; if album { x["n"] = from + i + 1; x["art"] = "" }; return x }
                pages[n].total = total; pages[n].next = next; pages[n].state = "pronta"
            case .login: pages[n].state = "entrar"
            case .foreign: pages[n].state = "alheia"
            case .offline: pages[n].state = "fora"
            }
            guard n == pages.count - 1 else { return }
            grow(first)
        }
    }
    /// Only what arrived comes in: the cover in flight, the scroll and whatever is under the mouse stay as they are.
    private func grow(_ first: Bool) {
        let old = table.numberOfRows, keep = first ? 1 : old; rows = build()
        guard old == keep || first && old > 0, rows.count >= keep else { return refill(top: false) }
        table.beginUpdates()
        if old > keep { table.removeRows(at: IndexSet(keep..<old), withAnimation: []) }
        if rows.count > keep { table.insertRows(at: IndexSet(keep..<rows.count), withAnimation: []) }
        table.endUpdates(); if let p = pages.last { crown?.count(caption(p)) }
        resized(); if first { layoutSubtreeIfNeeded(); cascade(max(0, 0.16 - CACurrentMediaTime() + (pages.last?.born ?? 0)), skip: 1, keep: 1) }
    }
    private func caption(_ p: Page) -> String { sort(p.item) == "playlist" && p.total > 0 ? (p.total == 1 ? tr("1 música") : tr("%@ músicas", p.total)) : p.item["artist"] as? String ?? "" }
    private var crown: Hero?
    /// After signing in, or after an error.
    func retry(_ asked: Bool = false) { if let p = pages.last, asked || p.state == "entrar" { load(); refill(top: false) } }

    // MARK: Pills: dragging scrolls, holding and dragging moves them

    private func lift(_ on: Bool) {
        holding = on; guard !on else { return }
        order = row.subviews.compactMap { $0 as? Pill }.sorted { $0.frame.midX < $1.frame.midX }.map(\.id); UserDefaults.standard.set(order, forKey: "abas")
        settlePills(nil); DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in if let self, !holding, !inside { pills() } }
    }
    private func shuffle(_ p: Pill) { p.scrollToVisible(p.bounds.insetBy(dx: -24, dy: 0)); settlePills(p) }
    private func settlePills(_ held: Pill?) {
        var x: CGFloat = 0
        for q in row.subviews.compactMap({ $0 as? Pill }).sorted(by: { $0.frame.midX < $1.frame.midX }) {
            if q !== held, q.frame.minX != x { NSAnimationContext.runAnimationGroup { $0.duration = 0.2; q.animator().setFrameOrigin(CGPoint(x: x, y: 1)) } }
            x += q.frame.width + 6
        }
    }
    func open(_ id: String) { pages = []; if !query.isEmpty { field.stringValue = ""; query = ""; found = [] }; tab = id; refill(); layoutSubtreeIfNeeded(); cascade(0); act.busy() }
    func flip(_ id: String) { if folders.remove(id) == nil { folders.insert(id) }; UserDefaults.standard.set(Array(folders), forKey: "pastas"); refill(top: false) }

    // MARK: Search

    func type(_ t: String) { field.stringValue = t; typed() }
    private func typed() {
        let q = String(field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).prefix(200)); guard q != query else { return }
        if q.isEmpty { kind = "" }
        query = q; later?.cancel(); found = []; wait = false; lost = false
        if let remote = act.remote, q.count > 1, spotifyLink(q) == nil { // waits for the typing to stop, so no requests are wasted
            wait = true; let w = DispatchWorkItem { remote(q) { [weak self] r in guard let self, query == q else { return }; wait = false; lost = r == nil; found = r ?? []; refill(top: false); layoutSubtreeIfNeeded(); cascade(0) } }
            later = w; DispatchQueue.main.asyncAfter(deadline: .now() + 0.4, execute: w)
        }
        refill(); act.busy()
    }
    /// Enter plays the first of the list; if the search hasn't arrived yet, Spotify's best result.
    func enter() {
        guard !query.isEmpty else { return }
        for r in rows { if case .item(let i, _) = r { return act.pick(i) }; if case .action(_, _, let go) = r { return go() } }
        act.find(query, kind.isEmpty ? "track" : kind)
    }
    func controlTextDidChange(_ n: Notification) { typed() }
    func control(_ c: NSControl, textView: NSTextView, doCommandBy s: Selector) -> Bool {
        if s == #selector(insertNewline) { typed(); enter(); return true }
        if s == #selector(cancelOperation) { if field.stringValue.isEmpty { act.close() } else { type("") }; return true }
        return false
    }

    // MARK: List

    func numberOfRows(in t: NSTableView) -> Int { rows.count }
    func tableView(_ t: NSTableView, heightOfRow i: Int) -> CGFloat { switch rows[i] { case .head: return 32; case .hero: return 300; case .ghost: return 56; case .note(_, let b, _): return b == nil ? 90 : 140; default: return 56 } }
    func tableView(_ t: NSTableView, viewFor c: NSTableColumn?, row i: Int) -> NSView? {
        if case .hero(let x) = rows[i] {
            let uri = x["uri"] as? String ?? "", text = pages.last.map(caption) ?? ""
            if let h = crown, h.uri == uri { h.count(text); return h } // the same cover while the page is open
            let h = Hero(); h.uri = uri; crown = h
            h.show(x, sub: text, round: sort(x) == "artist", covers, play: { [weak self] in self?.act.pick(x) }, mix: { [weak self] in self?.act.pick(x.merging(["mix": true]) { $1 }) })
            return h
        }
        if case .ghost(let n) = rows[i] { return Ghost(n) }
        if case .note(let s, let b, let go) = rows[i] { let n = Note(); n.show(tr(s), b, go); return n }
        if let p = pages.last, p.state == "pronta", p.next != nil, i > rows.count - 30 { DispatchQueue.main.async { [weak self] in if self?.pages.last?.state == "pronta" { self?.load() } } } // near the end, fetch more
        let v = t.makeView(withIdentifier: Cell.id, owner: nil) as? Cell ?? Cell(); v.identifier = Cell.id
        switch rows[i] {
        case .hero, .note, .ghost: break
        case .head(let s): v.head(tr(s))
        case .folder(let id, let name, let n, let d, let open): v.plain(name, n == 1 ? "1 playlist" : "\(n) playlists", icon: open ? "folder" : "folder.fill", depth: d, open: open) { [weak self] in self?.flip(id) }
        case .action(let t, let icon, let go): v.plain(tr(t), "", icon: icon, depth: 0, open: nil, go)
        case .item(let x, let d):
            let add = act.enqueue.flatMap { f in sort(x) == "track" && x["hop"] == nil && x["uri"] != nil && tab != "fila" || !query.isEmpty && sort(x) == "track" ? { f(x) } : nil }
            v.item(x, round: sort(x) == "artist", depth: d, covers, scale: window?.backingScaleFactor ?? 2, add: add, live: !isNow(x) && playing(x), inside: isNow(x) ? nil : { [weak self] in self?.act.pick(x) }, enterable(x) ? { [weak self, weak v] in if let v { self?.enter(x, v) } } : isNow(x) ? nil : { [weak self] in self?.act.pick(x) })
        }
        return v
    }
    private func playing(_ x: Info) -> Bool { sort(x) == "track" && x["hop"] == nil && x["title"] as? String == now?["title"] as? String && (x["artist"] as? String ?? "").prefix(6) == (now?["artist"] as? String ?? "").prefix(6) }
    private func isNow(_ x: Info) -> Bool { x["agora"] != nil }
}

private final class Flat: NSView { override var isFlipped: Bool { true } }

/// The pill strip: the mouse wheel also moves it sideways.
private final class Strip: NSScrollView {
    override func scrollWheel(with e: NSEvent) { abs(e.scrollingDeltaX) > abs(e.scrollingDeltaY) || e.scrollingDeltaY == 0 ? super.scrollWheel(with: e) : slide(-e.scrollingDeltaY * (e.hasPreciseScrollingDeltas ? 1 : 24)) }
    func slide(_ d: CGFloat, glide: Bool = false) {
        let most = max(0, (documentView?.frame.width ?? 0) - contentView.bounds.width), to = CGPoint(x: max(0, min(most, contentView.bounds.minX + d)), y: 0)
        guard glide else { contentView.scroll(to: to); return reflectScrolledClipView(contentView) }
        NSAnimationContext.runAnimationGroup { $0.duration = 0.5; $0.timingFunction = .init(controlPoints: 0.1, 0.8, 0.2, 1); contentView.animator().setBoundsOrigin(to) }
    }
}

/// Collection pill: click opens, drag scrolls the strip, holding releases it to change places.
private final class Pill: NSView, Tappable {
    var id = "", lifted: ((Bool) -> Void)?, carried: () -> Void = {}
    private let act: () -> Void, name: NSTextField
    private var grab = CGPoint.zero, last = CGPoint.zero, speed: CGFloat = 0, moved = false, up = false, hold: DispatchWorkItem?
    var tappable: Bool { true }
    init(_ t: String, on: Bool, _ act: @escaping () -> Void) {
        self.act = act; name = words(t, 12, .semibold, on ? 1 : 0.7); super.init(frame: CGRect(x: 0, y: 0, width: ceil(name.frame.width) + 24, height: 28)); wantsLayer = true
        name.frame.origin = CGPoint(x: 12, y: (28 - name.frame.height) / 2); addSubview(name); layer?.cornerRadius = 14; layer?.backgroundColor = rgba(255, 236, 210, on ? 0.26 : 0.09)
        setAccessibilityElement(true); setAccessibilityRole(.button); setAccessibilityLabel(t)
    }
    required init?(coder: NSCoder) { nil }
    override func hitTest(_ p: NSPoint) -> NSView? { frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func accessibilityPerformPress() -> Bool { act(); return true }
    private func raise(_ on: Bool) {
        up = on; layer?.zPosition = on ? 10 : 0; lifted?(on); guard let l = layer else { return }
        let to: CGFloat = on ? 1.1 : 1, c = CGPoint(x: bounds.midX - l.anchorPoint.x * bounds.width, y: bounds.midY - l.anchorPoint.y * bounds.height)
        let t = CATransform3DTranslate(CATransform3DScale(CATransform3DMakeTranslation(c.x, c.y, 0), to, to, 1), -c.x, -c.y, 0)
        spring(l, "transform", NSValue(caTransform3D: l.presentation()?.transform ?? l.transform), NSValue(caTransform3D: t), stiff: 320, damp: 20); l.transform = t; if on { layer?.backgroundColor = rgba(255, 210, 160, 0.42) }
    }
    override func mouseDown(with e: NSEvent) {
        grab = convert(e.locationInWindow, from: nil); last = e.locationInWindow; moved = false; speed = 0
        guard lifted != nil else { return }
        let w = DispatchWorkItem { [weak self] in if let self, !moved { raise(true) } }; hold = w; DispatchQueue.main.asyncAfter(deadline: .now() + 0.3, execute: w)
    }
    override func mouseDragged(with e: NSEvent) {
        let p = e.locationInWindow, d = p.x - last.x
        if up { let x = (superview?.convert(p, from: nil).x ?? 0) - grab.x; frame.origin.x = max(0, min((superview?.bounds.width ?? 0) - frame.width, x)); carried(); last = p; return }
        if !moved { guard abs(d) > 4 else { return }; moved = true; hold?.cancel() }
        (enclosingScrollView as? Strip)?.slide(-d); speed = speed * 0.5 + d * 0.5; last = p
    }
    override func mouseUp(with e: NSEvent) {
        hold?.cancel()
        if up { raise(false) } else if moved { if abs(speed) > 1.5 { (enclosingScrollView as? Strip)?.slide(-speed * 9, glide: true) } } else if bounds.contains(convert(e.locationInWindow, from: nil)) { act() }
    }
}

/// Top of the page: big cover, name and the play buttons.
private final class Hero: NSView {
    private let art = Still(), name = words("", 20, .bold), sub = words("", 12, .medium, 0.6)
    private var buttons: [GlassButton] = []
    var uri = ""
    func count(_ s: String) { guard s != sub.stringValue else { return }; sub.wantsLayer = true; let f = CATransition(); f.type = .fade; f.duration = 0.25; sub.layer?.add(f, forKey: "n"); sub.stringValue = s }
    let cover = CGRect(x: (Library.width - 16 - 168) / 2, y: 8, width: 168, height: 168)
    var picture: Any? { art.contents }
    override var isFlipped: Bool { true }
    init() { super.init(frame: .zero); wantsLayer = true; art.masksToBounds = true; art.contentsGravity = .resizeAspectFill; art.backgroundColor = rgba(255, 255, 255, 0.08); layer?.addSublayer(art); for l in [name, sub] { l.alignment = .center; l.lineBreakMode = .byTruncatingTail; addSubview(l) } }
    required init?(coder: NSCoder) { nil }
    func hide(_ on: Bool) { art.opacity = on ? 0 : 1 }
    func show(_ x: Info, sub s: String, round: Bool, _ covers: Covers, play: @escaping () -> Void, mix: @escaping () -> Void) {
        name.stringValue = x["title"] as? String ?? ""; name.toolTip = name.stringValue; sub.stringValue = s; art.cornerRadius = round ? 84 : 12
        covers.thumb(x["art"] as? String ?? "", max: 400) { [weak self] i, late in if let self { reveal(art, i, late) } }
        buttons = [GlassButton("Tocar", icon: "play.fill", main: true, size: 13, act: play), GlassButton("Aleatório", icon: "shuffle", size: 13, act: mix)]; buttons.forEach(addSubview)
    }
    override func layout() {
        super.layout(); let w = bounds.width; art.frame = cover; name.frame = CGRect(x: 12, y: 188, width: w - 24, height: 26); sub.frame = CGRect(x: 12, y: 216, width: w - 24, height: 16)
        var x = (w - buttons.reduce(10) { $0 + $1.frame.width }) / 2; for b in buttons { b.frame.origin = CGPoint(x: x, y: 244); x += b.frame.width + 10 }
    }
}
/// Placeholder row. Only shows if the list takes long, and breathes slowly until the tracks arrive.
private final class Ghost: NSView {
    private let parts = [Still(), Still(), Still()], n: Int, all = Still()
    override var isFlipped: Bool { true }
    init(_ n: Int) {
        self.n = n; super.init(frame: .zero); wantsLayer = true; layer?.addSublayer(all)
        for (p, r) in zip(parts, [6, 5, 4] as [CGFloat]) { p.backgroundColor = rgba(255, 255, 255, 0.1); p.cornerRadius = r; all.addSublayer(p) }
        let t = CACurrentMediaTime() + 0.2 + Double(n) * 0.04
        let i = CABasicAnimation(keyPath: "opacity"); i.fromValue = 0; i.duration = 0.35; i.beginTime = t; i.fillMode = .backwards; all.add(i, forKey: "entra")
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        for p in parts { let b = CABasicAnimation(keyPath: "opacity"); b.fromValue = 1; b.toValue = 0.45; b.duration = 0.9; b.autoreverses = true; b.repeatCount = .infinity; b.beginTime = t + 0.35; b.timingFunction = .init(name: .easeInEaseOut); p.add(b, forKey: "respira") }
    }
    required init?(coder: NSCoder) { nil }
    override func layout() {
        super.layout(); let w = bounds.width; all.frame = bounds
        parts[0].frame = CGRect(x: 8, y: 6, width: 44, height: 44); parts[1].frame = CGRect(x: 64, y: 14, width: (w - 130) * [0.8, 0.55, 0.7, 0.45][n % 4], height: 10); parts[2].frame = CGRect(x: 64, y: 32, width: (w - 130) * [0.4, 0.3, 0.5, 0.35][n % 4], height: 8)
    }
}
/// Message in the middle of the list, with a button when there is something to do.
private final class Note: NSView {
    private var text = words("", 13, .medium, 0.65, wrap: 260), button: GlassButton?
    override var isFlipped: Bool { true }
    func show(_ s: String, _ b: String?, _ go: @escaping () -> Void) { wantsLayer = true; text = words(s, 13, .medium, 0.65, wrap: 260); text.alignment = .center; addSubview(text); if let b { let x = GlassButton(b, main: true, size: 12, act: go); addSubview(x); button = x } }
    override func layout() { super.layout(); text.frame.origin = CGPoint(x: (bounds.width - 260) / 2, y: 18); button?.frame.origin = CGPoint(x: (bounds.width - (button?.frame.width ?? 0)) / 2, y: text.frame.maxY + 14) }
}

/// A row: cover, name and detail. Also serves as a heading, folder and shortcut.
private final class Cell: NSView, Tappable {
    var tappable: Bool { act != nil }
    static let id = NSUserInterfaceItemIdentifier("linha")
    private let lit = Still(), art = Still(), pic = NSImageView(), name = words("", 13, .semibold, 0.95), sub = words("", 11, .regular, 0.55), arrow = NSImageView()
    private let veil = Still(), start = NSImageView(), lead = words("", 14, .medium, 0.6), time = words("", 11, .regular, 0.5)
    var cover: CGRect { art.frame }
    var picture: Any? { art.contents }
    func hide(_ on: Bool) { art.opacity = on ? 0 : 1 }
    private var live = false, play: (() -> Void)?
    private var plus: IconButton!, act: (() -> Void)?, add: (() -> Void)?, url = "", depth = 0, title = false
    override var isFlipped: Bool { true }
    init() {
        super.init(frame: .zero); wantsLayer = true
        lit.backgroundColor = rgba(255, 255, 255, 0.1); lit.cornerRadius = 12; lit.opacity = 0; art.masksToBounds = true; art.contentsGravity = .resizeAspectFill; art.backgroundColor = rgba(255, 255, 255, 0.08)
        layer?.addSublayer(lit); layer?.addSublayer(art); veil.backgroundColor = rgba(0, 0, 0, 0.55); veil.opacity = 0; layer?.addSublayer(veil); start.contentTintColor = .white; start.isHidden = true; lead.alignment = .center; time.alignment = .right; pic.contentTintColor = Bar.amber; arrow.contentTintColor = NSColor(white: 1, alpha: 0.5)
        plus = IconButton("text.badge.plus", "Colocar na fila", size: 14) { [weak self] in guard let self else { return }; add?(); plus.icon("checkmark"); DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in self?.plus.icon("text.badge.plus") } }
        plus.toolTip = tr("Colocar na fila"); plus.isHidden = true
        for l in [name, sub] { l.lineBreakMode = .byTruncatingTail }
        for v in [pic, name, sub, arrow, lead, time, start, plus!] as [NSView] { addSubview(v) }
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))
    }
    required init?(coder: NSCoder) { nil }
    private func set(_ n: String, _ s: String, _ d: Int, _ a: (() -> Void)?) {
        name.stringValue = n; sub.stringValue = s; depth = d; act = a; add = nil; play = nil; live = false; lead.stringValue = ""; time.stringValue = ""; hide(false); layer?.removeAllAnimations(); url = ""; title = false; art.contents = nil; art.removeAnimation(forKey: "capa"); art.isHidden = false; pic.image = nil; arrow.image = nil; glow(false); plus.icon("text.badge.plus")
        name.font = .systemFont(ofSize: 13, weight: .semibold); name.textColor = NSColor(white: 1, alpha: 0.95); toolTip = s.isEmpty ? n : "\(n) · \(s)"
        setAccessibilityElement(true); setAccessibilityRole(a == nil ? .staticText : .button); setAccessibilityLabel(s.isEmpty ? n : "\(n), \(s)"); needsLayout = true
    }
    func head(_ t: String) { set(t.uppercased(), "", 0, nil); title = true; art.isHidden = true; name.font = .systemFont(ofSize: 11, weight: .bold); name.textColor = NSColor(white: 1, alpha: 0.5); toolTip = nil }
    func plain(_ n: String, _ s: String, icon: String, depth: Int, open: Bool?, _ go: @escaping () -> Void) {
        set(n, s, depth, go); art.cornerRadius = 8; pic.image = NSImage(systemSymbolName: icon, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 17, weight: .medium))
        if let open { arrow.image = NSImage(systemSymbolName: open ? "chevron.down" : "chevron.right", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 11, weight: .bold)) }
    }
    func item(_ i: Info, round: Bool, depth: Int, _ covers: Covers, scale: CGFloat, add: (() -> Void)?, live on: Bool, inside: (() -> Void)?, _ go: (() -> Void)?) {
        set(i["title"] as? String ?? "", i["artist"] as? String ?? "", depth, go); self.add = add; play = inside; live = on; art.cornerRadius = round ? 22 : 6; veil.cornerRadius = art.cornerRadius
        if let n = i["n"] as? Int { lead.stringValue = "\(n)"; art.isHidden = true }
        if let ms = i["ms"] as? Int, ms > 0, i["context"] != nil { time.stringValue = "\(ms / 60000):" + String(format: "%02d", ms / 1000 % 60) }
        if on { name.textColor = Bar.amber }; glow(false)
        let u = i["art"] as? String ?? ""; url = u; guard !u.isEmpty else { return }
        covers.thumb(u, max: Int(44 * scale)) { [weak self] img, late in if let self, url == u { reveal(art, img, late) } }
    }
    override func layout() {
        super.layout(); let w = bounds.width, x = 8 + CGFloat(depth) * 18
        CATransaction.begin(); CATransaction.setDisableActions(true); lit.frame = bounds.insetBy(dx: 2, dy: 1); art.frame = CGRect(x: x, y: 6, width: 44, height: 44); veil.frame = art.frame; CATransaction.commit(); start.frame = art.frame; lead.frame = CGRect(x: x, y: 19, width: 44, height: 18); time.frame = CGRect(x: w - 50, y: 21, width: 38, height: 14)
        pic.frame = art.frame; let tx = x + 56, tail: CGFloat = add != nil || arrow.image != nil || !time.stringValue.isEmpty ? 48 : 12
        if title { name.frame = CGRect(x: 12, y: 11, width: w - 24, height: 15); sub.frame = .zero } else if sub.stringValue.isEmpty { name.frame = CGRect(x: tx, y: 19, width: w - tx - tail, height: 17); sub.frame = .zero }
        else { name.frame = CGRect(x: tx, y: 11, width: w - tx - tail, height: 17); sub.frame = CGRect(x: tx, y: 29, width: w - tx - tail, height: 15) }
        plus.frame = CGRect(x: w - 42, y: 11, width: 34, height: 34); arrow.frame = CGRect(x: w - 36, y: 18, width: 20, height: 20)
    }
    /// Under the mouse: play on the cover. Otherwise: the one playing stays marked.
    private func glow(_ on: Bool) {
        lit.opacity = on && act != nil ? 1 : 0; plus?.isHidden = !on || add == nil; time.isHidden = plus?.isHidden == false
        let show = play != nil && (on || live); start.isHidden = !show; lead.isHidden = show; veil.opacity = show && !art.isHidden ? 1 : 0
        if show { start.image = NSImage(systemSymbolName: on ? "play.fill" : "waveform", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 17, weight: .semibold)); start.contentTintColor = on ? .white : Bar.amber }
    }
    override func mouseEntered(with e: NSEvent) { glow(true) }
    override func mouseExited(with e: NSEvent) { glow(false) }
    override func hitTest(_ p: NSPoint) -> NSView? { guard let s = superview, bounds.contains(convert(p, from: s)) else { return nil }; return !plus.isHidden && plus.frame.contains(convert(p, from: s)) ? plus : self }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) {}
    override func mouseUp(with e: NSEvent) { let p = convert(e.locationInWindow, from: nil); if bounds.contains(p) { play != nil && art.frame.insetBy(dx: -4, dy: -6).contains(p) ? play?() : act?() } } // on the cover it plays, elsewhere it opens
    override func accessibilityPerformPress() -> Bool { guard let act else { return false }; act(); return true }
    override func menu(for e: NSEvent) -> NSMenu? {
        guard add != nil else { return nil }
        let m = NSMenu(), o = NSMenuItem(title: tr("Colocar na fila"), action: #selector(line), keyEquivalent: ""); o.target = self; m.addItem(o); return m
    }
    @objc private func line() { add?() }
}
