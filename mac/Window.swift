import AppKit
import ServiceManagement
import UniformTypeIdentifiers

// MARK: - Window

final class RoomWindow: NSWindow {
    /// In wallpaper mode it takes neither clicks nor keys.
    override var canBecomeKey: Bool { !ignoresMouseEvents }
    override var canBecomeMain: Bool { !ignoresMouseEvents }
    /// The green button and the macOS menu use the app's same full screen.
    var onFull: (() -> Void)?
    override func toggleFullScreen(_ sender: Any?) { onFull?() }
}

extension NSScreen {
    var displayID: CGDirectDisplayID { (deviceDescription[.init("NSScreenNumber")] as? NSNumber)?.uint32Value ?? 0 }
    var uuid: String {
        guard let id = CGDisplayCreateUUIDFromDisplayID(displayID)?.takeRetainedValue() else { return "" }
        return CFUUIDCreateString(nil, id) as String
    }
}

final class App: NSObject, NSMenuItemValidation, NSApplicationDelegate, NSMenuDelegate, NSWindowDelegate {
    let player = Player(), prefs = UserDefaults.standard
    var status: NSStatusItem!, window: RoomWindow?
    let view = SceneView(frame: .init(x: 0, y: 0, width: 1280, height: 720))
    var last: Info = ["status": "idle"], moving = false
    let recents = Recents(), playlists = Playlists(), account = Account()
    private var lineOf = "", lineAt: DispatchWorkItem?
    private var line: [Info] = [] { didSet { view.setLine(line) } }
    let jump = Jump(), updater = Updater(), desk = Backdrop(), awake = Awake()

    var mode: String { prefs.string(forKey: "mode") ?? "janela" }
    /// Minutes with the music stopped until the clock appears; 0 is never.
    var restMinutes: Int { prefs.object(forKey: "descanso") as? Int ?? (prefs.bool(forKey: "acordado") ? 0 : 10) }
    lazy var strip = TopStrip(view.top)
    var scene: String { prefs.string(forKey: "scene") ?? "auto" }

    func applicationDidFinishLaunching(_ n: Notification) {
        // From 3.1 on Discko opens as a normal window; whoever was in full screen changes once.
        if !prefs.bool(forKey: "dock") { prefs.set(true, forKey: "dock"); prefs.set("janela", forKey: "mode") }
        NSApp.mainMenu = mainMenu()
        status = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        status.button?.image = NSImage(systemSymbolName: "record.circle", accessibilityDescription: "Discko")
        let menu = NSMenu(); menu.delegate = self; status.menu = menu
        if !prefs.bool(forKey: "escolheu"), mode == "janela" { prefs.set("cheia", forKey: "mode") } // the welcome screen is in full screen
        view.command = { [weak self] in self?.handle($0, $1) }
        view.account = account.on ? account : nil
        account.changed = { [weak self] in
            guard let self else { return }
            let fresh = account.on && view.account == nil; view.account = account.on ? account : nil
            if fresh { readLine(after: 0, first: true) } else if !account.on { line = [] }
            view.intro?.heard(); view.panel?.fill(); if account.on, account.note.isEmpty { view.library?.retry() }
        }
        view.tracks = { [weak self] item, from, done in
            guard let self, let uri = item["uri"] as? String else { return }
            func ask() { account.on ? account.tracks(uri, from: from, done) : done(.login) }
            guard from == 0, uri.hasPrefix("spotify:playlist:") else { return ask() }
            playlists.tracks(String(uri.dropFirst(17))) { $0.map(done) ?? ask() } // first what is already on the Mac
        }
        view.trackID = { [weak self] in self?.playlists.id($0, $1, cutBy: $2) }
        Craft.start { [weak self] in guard let self else { return }; if scene.hasPrefix("tema:") { view.refresh(); configure() }; view.panel?.fill() }
        watchDesk(); place(alpha: ambient ? 0 : 1); if ambient { window?.orderOut(nil) } // only comes on stage when the music plays
        player.onChange = { [weak self] s in 
            guard let self else { return }
            self.last = s; self.heed(); self.awake.look()
            self.view.update(self.jump.look(s))
            if self.jump.active { return } // the ones in between enter neither the room nor the recents
            let now = "\(s["key"] ?? "")\(s["shuffle"] ?? "")"; if now != self.lineOf { self.lineOf = now; self.readLine(after: 1.5) }
            if self.recents.note(s) { self.view.setShelf(self.recents.list) }
            self.playlists.changed { l in self.view.setCrates(l); if let a = l.lazy.flatMap(\.items).first(where: { $0["uri"] as? String == DJ.uri })?["art"] as? String { self.player.dj.art = a } }
            self.recents.changed { self.view.setShelf(self.recents.list) }
        }
        jump.next = { [weak self] in self?.player.send(.next) }
        awake.wanted = { [weak self] in
            guard let self, mode == "cheia", !prefs.bool(forKey: "deixaApagar"), let w = window else { return false }
            return last["playing"] as? Bool == true && w.isVisible && w.occlusionState.contains(.visible)
        }
        awake.start(); player.start()
        Studio.use = { [weak self] in self?.prefs.set($0, forKey: "scene"); self?.configure(); self?.view.panel?.fill() }
        updater.changed = { [weak self] in self?.showUpdate() }; updater.leaving = { [weak self] in self?.account.handOver() }; updater.watch()
        if !prefs.bool(forKey: "escolheu") { view.openIntro(self, .hello); introMoved() }
        NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in
            self?.screensChanged()
        }
        if prefs.bool(forKey: "descansar") { DispatchQueue.main.asyncAfter(deadline: .now() + 5) { self.restNow() } } // --args -descansar 1
        Timer.scheduledTimer(withTimeInterval: 300, repeats: true) { [weak self] _ in self?.configure() }
    }

    /// The button in the room's top corner. The menu has the same option, for whoever uses the room behind the icons.
    private func showUpdate() { view.setNews(updater.step) { [weak self] in self?.updater.go() } }
    @objc func update() { updater.go() }

    /// Closing the window doesn't quit the app; clicking the Dock icon brings it back.
    func applicationShouldTerminate(_ a: NSApplication) -> NSApplication.TerminateReply { Studio.open?.leave() == false ? .terminateCancel : .terminateNow }
    func applicationShouldTerminateAfterLastWindowClosed(_ a: NSApplication) -> Bool { false }
    func applicationWillTerminate(_ n: Notification) { player.stop() }
    func applicationShouldHandleReopen(_ a: NSApplication, hasVisibleWindows: Bool) -> Bool {
        if ambient, !dismissed, window?.isVisible != true { leaveWall() } else { show() } // while waiting for the music, the Dock is still the way out
        return false
    }
    @objc func show() {
        if let w = window, w.isMiniaturized { w.deminiaturize(nil) }
        else if window?.isVisible != true { place() }
        else if mode == "fundo" { leaveWall() } // in wallpaper mode, clicking the Dock is the way out
        else { window?.makeKeyAndOrderFront(nil) }
        NSApp.activate(ignoringOtherApps: true)
    }

    func windowDidChangeOcclusionState(_ n: Notification) {
        guard let w = n.object as? NSWindow, w === window else { return }
        awake.look()
        if mode == "fundo" { return desk.look() }
        player.relaxed = !w.occlusionState.contains(.visible) && !prefs.bool(forKey: "crackle")
    }

    func configure() {
        let hour = Calendar.current.component(.hour, from: Date())
        let s = scene == "auto" ? Theme.now(hour) : scene
        let here = targetScreen().uuid
        strip.follow(window, on: mode == "cheia" && window?.isVisible == true && view.intro == nil && !prefs.bool(forKey: "barraDoMac"))
        view.wall(mode == "fundo" ? shade(targetScreen()) : nil); desk.follow(window, on: mode == "fundo" && window?.isVisible == true); awake.look()
        view.taste = Taste(prefs); view.wantsWords = prefs.bool(forKey: "letra")
        view.configure(scene: s, choice: scene, crackle: prefs.bool(forKey: "crackle"), full: mode != "janela", rest: mode == "fundo" ? 0 : Double(restMinutes) * 60,
                       displays: NSScreen.screens.map { Display(id: $0.uuid, name: $0.localizedName, frame: $0.frame, current: $0.uuid == here) })
    }

    /// Chosen display; otherwise, the first external one that isn't the main one.
    func targetScreen() -> NSScreen {
        let all = NSScreen.screens, rest = all.dropFirst()
        if let id = prefs.string(forKey: "screen"), let s = all.first(where: { $0.uuid == id }) { return s }
        return rest.first { CGDisplayIsBuiltin($0.displayID) == 0 } ?? rest.first ?? all[0]
    }

    /// Entering or leaving a game fires several notifications in a row. Waits for things to settle and adjusts the same window:
    /// recreating it at every notification made the screen blink.
    private var settle: DispatchWorkItem?
    private func screensChanged(retries: Int = 4) {
        settle?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            let known = self.prefs.string(forKey: "screen").map { id in NSScreen.screens.contains { $0.uuid == id } } ?? true
            if self.moving || (!known && retries > 0) { return self.screensChanged(retries: retries - 1) } // the display may just be coming back
            if self.mode != "janela", let w = self.window, w.isVisible {
                let f = self.targetScreen().frame
                if w.frame != f { w.setFrame(f, display: true) }
            }
            self.configure()
        }
        settle = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.7, execute: work)
    }

    /// Changes display or mode with a short fade: no window blinking or stretching.
    func transition(_ change: @escaping () -> Void) {
        guard !moving else { return }
        guard let old = window, old.isVisible else { change(); place(); return }
        moving = true
        NSAnimationContext.runAnimationGroup({ c in
            c.duration = 0.2; c.timingFunction = .init(name: .easeIn); old.animator().alphaValue = 0
        }, completionHandler: {
            change(); self.place(alpha: 0)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.12) {
                NSAnimationContext.runAnimationGroup({ c in
                    c.duration = 0.38; c.timingFunction = .init(name: .easeOut); self.window?.animator().alphaValue = 1
                }, completionHandler: { self.moving = false })
            }
        })
    }

    @objc func toggleFull() { transition { self.prefs.set(self.mode == "cheia" ? "janela" : "cheia", forKey: "mode") } }
    func move(to uuid: String) { transition { self.prefs.set(uuid, forKey: "screen") } }
    @objc func nextScreen() {
        let all = NSScreen.screens.map(\.uuid)
        guard all.count > 1, let i = all.firstIndex(of: targetScreen().uuid) else { return }
        move(to: all[(i + 1) % all.count])
    }

    func windowDidBecomeKey(_ n: Notification) { view.focused(true) }
    func windowDidResignKey(_ n: Notification) { view.focused(false) }
    func windowDidMove(_ n: Notification) { remember() }
    func windowDidResize(_ n: Notification) { remember() }
    private func remember() {
        guard mode == "janela", !moving, let w = window, w.isVisible, let s = w.screen else { return }
        prefs.set(NSStringFromRect(w.frame), forKey: "frame")
        if s.uuid != targetScreen().uuid { prefs.set(s.uuid, forKey: "screen"); configure() }
    }

    // MARK: Wallpaper only while playing

    /// The room behind the icons appears on play and, once the music stops, gives the wallpaper back.
    private var ambient: Bool { mode == "fundo" && prefs.bool(forKey: "soTocando") }
    private var sounding = false, dismissed = false, leaving: DispatchWorkItem?
    private func heed() {
        let on = last["playing"] as? Bool ?? false
        guard on != sounding else { return }
        sounding = on
        if ambient { on ? reveal() : retire() }
    }
    private func reveal() {
        leaving?.cancel(); leaving = nil
        guard !dismissed, !moving else { return } // hidden from the menu, only comes back through it
        if window?.isVisible != true { place(alpha: 0); readLine(after: 0) } // while hidden, the queue wasn't being read
        fadeRoom(to: 1, 0.8)
    }
    /// Waits a little: a short pause or a song change doesn't take the room away.
    private func retire(after d: Double = 20) {
        leaving?.cancel()
        let w = DispatchWorkItem { [weak self] in
            guard let self, ambient, !sounding, window?.isVisible == true else { return }
            if moving { return retire(after: 1) }
            fadeRoom(to: 0, 1.2) { [weak self] in
                guard let self, ambient, !sounding, !moving else { return }
                window?.orderOut(nil); configure()
            }
        }
        leaving = w; DispatchQueue.main.asyncAfter(deadline: .now() + d, execute: w)
    }
    private func fadeRoom(to a: CGFloat, _ d: Double, _ done: (() -> Void)? = nil) {
        NSAnimationContext.runAnimationGroup({ c in
            c.duration = d; c.timingFunction = .init(name: .easeInEaseOut); window?.animator().alphaValue = a
        }, completionHandler: done)
    }
    /// Turning the option on in another mode already takes the room behind the icons.
    @objc func toggleAmbient() {
        if ambient {
            prefs.set(false, forKey: "soTocando"); leaving?.cancel()
            if window?.isVisible != true { show() } else { fadeRoom(to: 1, 0.3) }
        } else if mode == "fundo" { prefs.set(true, forKey: "soTocando"); if !sounding { retire() } }
        else { prefs.set(true, forKey: "soTocando"); enterWall() }
    }

    func place(alpha: CGFloat = 1) {
        dismissed = false; leaving?.cancel(); if ambient, !sounding { retire() }
        window?.contentView = nil
        window?.delegate = nil
        window?.orderOut(nil)
        let screen = targetScreen(), windowed = mode == "janela"
        var frame = screen.frame
        if windowed {
            let v = screen.visibleFrame, tall = v.height > v.width
            let w = v.width * (tall ? 0.6 : 0.7), h = tall ? w * 16 / 9 : w * 9 / 16
            frame = NSRect(x: v.midX - w / 2, y: v.midY - h / 2, width: w, height: h)
            if let saved = prefs.string(forKey: "frame").map(NSRectFromString), v.contains(NSPoint(x: saved.midX, y: saved.midY)), saved.width > 200 {
                frame = saved
                frame.size.width = min(frame.width, v.width); frame.size.height = min(frame.height, v.height)
                frame.origin.x = min(max(frame.minX, v.minX), v.maxX - frame.width); frame.origin.y = min(max(frame.minY, v.minY), v.maxY - frame.height)
            }
        }
        let style: NSWindow.StyleMask = windowed ? [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView] : [.borderless]
        let win = RoomWindow(contentRect: frame, styleMask: style, backing: .buffered, defer: false)
        win.onFull = { [weak self] in self?.toggleFull() }
        win.isReleasedWhenClosed = false
        win.title = "Discko"
        win.titleVisibility = .hidden
        win.titlebarAppearsTransparent = true
        win.backgroundColor = .black
        win.alphaValue = alpha
        win.minSize = NSSize(width: 360, height: 360)
        if mode == "fundo" {
            win.level = .init(Int(CGWindowLevelForKey(.desktopWindow)) + 1)
            win.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
            win.ignoresMouseEvents = true; win.canHide = false // "Hide Others" doesn't take the wallpaper along
        } else if windowed {
            win.collectionBehavior = [.fullScreenPrimary]
        }
        view.autoresizingMask = [.width, .height]; view.wall(mode == "fundo" ? shade(screen) : nil)
        view.frame = NSRect(origin: .zero, size: frame.size)
        win.contentView = view
        win.setFrame(frame, display: true)
        window = win
        win.delegate = self
        configure()
        if mode == "fundo" { win.orderFront(nil) } else { win.makeKeyAndOrderFront(nil); win.makeFirstResponder(view) }
        configure()
    }

    /// The queue is only read when the song changes or someone opens "See all": few requests.
    func readLine(after d: Double, first: Bool = false, tries: Int = 2) {
        lineAt?.cancel(); guard account.on, !jump.active, last["status"] as? String == "track", last["talk"] == nil, player.speaksSpotify else { return }
        let w = DispatchWorkItem { [weak self] in
            guard let self, window?.isVisible == true else { return }
            account.queue { [weak self] now, l in
                guard let self, let l, !jump.active else { return }
                // Spotify takes a moment to learn about the song change
                if now != last["title"] as? String { if tries > 0 { readLine(after: 2.5, first: first, tries: tries - 1) }; return }
                line = l; if first { view.showLine() }
            }
        }
        lineAt = w; DispatchQueue.main.asyncAfter(deadline: .now() + d, execute: w)
    }

    /// Goes to song `n` of the queue without showing the ones in between.
    private func leap(_ n: Int) {
        guard n > 0, n <= line.count else { return }
        let rows = Array(line.prefix(n)), now = last["title"] as? String ?? "", list = player.dj.context, track = rows[n - 1]["uri"] as? String ?? ""
        lineAt?.cancel()
        let whole = n > 1 && account.on && player.needsAccountForContext && last["dj"] == nil && last["shuffle"] as? Bool == false && (list.hasPrefix("spotify:playlist:") || list.hasPrefix("spotify:album:"))
        // only goes straight there if the list has exactly these songs, in this order, right after the current one; otherwise it would lose what the person queued
        func direct(_ done: @escaping (Bool) -> Void) {
            func check(_ f: Fetch) {
                guard case .rows(let l, _, _) = f, let at = l.firstIndex(where: { $0["uri"] as? String == track }), at >= n, l[at - n]["title"] as? String == now,
                      zip(l[(at - n + 1)...at], rows).allSatisfy({ $0["uri"] as? String == $1["uri"] as? String }), jump.active else { return done(false) }
                account.play(track, in: list) { [weak self] ok in done(ok); if ok { self?.player.refresh(force: true) } }
            }
            guard list.hasPrefix("spotify:playlist:") else { return account.tracks(list, from: 0, check) }
            playlists.tracks(String(list.dropFirst(17))) { [weak self] f in f.map(check) ?? self?.account.tracks(list, from: 0, check) }
        }
        jump.go(rows, from: last, direct: whole ? direct : nil)
        view.update(jump.look(last))
        line = line.dropFirst(n).enumerated().map { i, x in x.merging(["hop": i + 1]) { $1 } }
    }

    /// Requests coming from the scene.
    func handle(_ cmd: String, _ value: Any?) {
        let text = value as? String
        if jump.active {
            if cmd == "seek" { return } // hasn't reached the song yet
            if ["playpause", "next", "previous", "vibe", "find"].contains(cmd) || cmd == "pick" && (value as? Info)?["hop"] == nil { jump.cancel() }
        }
        switch cmd {
        case "playpause": player.send(.playpause)
        case "next": player.send(.next)
        case "vibe": player.send(.play(DJ.uri)) // calling the DJ again starts another sequence
        case "previous": player.send(.previous)
        case "seek": if let ms = value as? Int { player.send(.seek(max(0, ms))) }
        case "open": player.open()
        case "page": // song: the album with it marked; artist and album: their page
            let key = last["key"] as? String ?? "", at = playlists.home(last["title"] as? String ?? "", Double(last["duration"] as? Int ?? 0) / 1000, cutBy: last["dj"] != nil ? last["artist"] as? String : nil), track = key.hasPrefix("spotify:track:") ? key : at?.track
            player.open(at: last["talk"] != nil ? nil : [track, at?.artist, at?.album][min(2, max(0, value as? Int ?? 0))])
        case "volume": if let v = value as? Int { player.send(.volume(min(100, max(0, v)))) }
        case "shuffle": player.send(.shuffle(text == "on"))
        case "repeat": if let text, ["off", "context", "track"].contains(text) { player.send(.repeating(text)) }
        case "like": player.send(.like)
        case "pick":
            guard let r = value as? Info else { return }
            if let n = r["hop"] as? Int { return leap(n) } // playing the song alone would lose the rest of the queue
            if let track = r["uri"] as? String, let c = r["context"] as? String {
                guard player.needsAccountForContext, account.on else { return player.send(.playIn(track, c)) }
                return account.play(track, in: c) { [weak self] ok in ok ? self?.player.refresh(force: true) : self?.player.send(.play(track)) }
            }
            if r["mix"] != nil, r["uri"] as? String != DJ.uri { player.send(.shuffle(true)) }
            let uri = r["uri"] as? String ?? "", q = "\(r["title"] ?? "") \(r["artist"] ?? "")"
            if player.speaksSpotify, uri.range(of: "^spotify:(track|playlist|album|artist|show):[A-Za-z0-9]+$", options: .regularExpression) != nil { player.send(.play(uri)) }
            else if q.count > 1 { player.send(.search(String(q.prefix(200)), "track")) }
        case "find":
            guard let v = value as? [String], v.count == 2 else { return }
            guard player.cannotSearch, account.on else { return player.send(.search(v[0], v[1])) }
            account.search(v[0], kinds: [v[1]]) { [weak self] l in // plays the best result, without leaving the room
                if let u = l?.first?["uri"] as? String { self?.player.send(.play(u)) } else { self?.player.send(.search(v[0], v[1])) }
            }
        case "line": readLine(after: 0)
        case "connect": openConnect()
        case "reconnect": account.on && Account.valid(account.client) ? account.connect(account.client) : openConnect()
        case "settings": openSettings()
        case "skip": view.closeIntro(); introLeft()
        case "enqueue": if let u = (value as? Info)?["uri"] as? String { account.add(u) { [weak self] ok in ok ? self?.readLine(after: 1) : NSSound.beep() } }
        case "devices": player.fast.devices { [weak self] in self?.view.showDevices($0) }
        case "transfer": if let text { player.send(.transfer(text)) }
        case "words": toggleWords()
        case "toggleFull": toggleFull()
        case "wall": toggleWall()
        case "nextScreen": nextScreen()
        case "screen": if let text, NSScreen.screens.contains(where: { $0.uuid == text }) { move(to: text) }
        case "scene": if let text { prefs.set(text, forKey: "scene"); configure() }
        default: break
        }
    }

    // MARK: Menu

    @discardableResult
    private func add(_ title: String, _ sel: Selector, _ value: String? = nil, on: Bool = false, key: String = "", mods: NSEvent.ModifierFlags = .command, to m: NSMenu) -> NSMenuItem {
        let i = NSMenuItem(title: tr(title), action: sel, keyEquivalent: key)
        i.keyEquivalentModifierMask = mods
        i.target = self; i.representedObject = value; i.state = on ? .on : .off
        m.addItem(i); return i
    }
    private func sub(_ title: String, in menu: NSMenu) -> NSMenu {
        let i = NSMenuItem(title: tr(title), action: nil, keyEquivalent: ""), m = NSMenu(title: tr(title))
        i.submenu = m; menu.addItem(i); return m
    }

    /// Menu bar. Playback and View are rebuilt on opening, so the check marks are right.
    private func mainMenu() -> NSMenu {
        let bar = NSMenu(), app = sub("Discko", in: bar)
        app.addItem(withTitle: tr("Sobre o Discko"), action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        app.addItem(.separator())
        add("Ajustes…", #selector(openSettings), key: ",", to: app)
        add("Escolher app de música…", #selector(chooseApp), to: app)
        add("Sair da conta do Spotify", #selector(logOut), to: app)
        add("Ver a abertura de novo", #selector(replay), to: app)
        app.addItem(.separator())
        app.addItem(withTitle: tr("Ocultar o Discko"), action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: tr("Ocultar outros"), action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h").keyEquivalentModifierMask = [.command, .option]
        app.addItem(withTitle: tr("Mostrar tudo"), action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: tr("Encerrar o Discko"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let edit = sub("Editar", in: bar)
        for (t, a, k) in [("Recortar", #selector(NSText.cut(_:)), "x"), ("Copiar", #selector(NSText.copy(_:)), "c"), ("Colar", #selector(NSText.paste(_:)), "v"), ("Selecionar tudo", #selector(NSText.selectAll(_:)), "a")] { edit.addItem(withTitle: tr(t), action: a, keyEquivalent: k) }
        edit.addItem(.separator()); add("Buscar…", #selector(search), key: "f", to: edit)
        for t in ["Reprodução", "Visual"] { let m = sub(t, in: bar); m.delegate = self; menuNeedsUpdate(m) }
        let win = sub("Janela", in: bar)
        add("Mostrar o Discko", #selector(show), key: "0", to: win)
        win.addItem(withTitle: tr("Minimizar"), action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        add("Fechar", #selector(closeWindow), key: "w", to: win)
        NSApp.windowsMenu = win
        return bar
    }

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let m = NSMenu(); playback(m); m.addItem(.separator())
        if updater.step == .ready { add("Atualização disponível", #selector(update), to: m) }
        add(mode == "cheia" ? "Sair da tela cheia" : "Tela cheia", #selector(toggleFull), to: m); wallItem(m)
        return m
    }

    private func wallItem(_ m: NSMenu) { add(mode == "fundo" ? "Sair do papel de parede" : "Papel de parede", #selector(toggleWall), to: m) }
    private func playback(_ menu: NSMenu, keys: Bool = false) {
        if last["status"] as? String == "track" {
            menu.addItem(withTitle: "\(last["title"] ?? "") · \(last["artist"] ?? "")", action: nil, keyEquivalent: "")
        }
        add("Tocar / pausar", #selector(control), "playpause", key: keys ? "p" : "", to: menu)
        add("Próxima", #selector(control), "next", key: keys ? "\u{F703}" : "", to: menu)
        add("Anterior", #selector(control), "previous", key: keys ? "\u{F702}" : "", to: menu)
    }
    private func sources(_ menu: NSMenu) {
        let so = sub("Fonte", in: menu)
        for (t, v) in [("Automática (Spotifast primeiro)", "auto"), ("Spotifast", "spotifast"), ("Spotify", "spotify"), ("Apple Music", "music"), ("YouTube Music", "youtube")] { add(t, #selector(setSource), v, on: player.choice == v, to: so) }
    }
    private func looks(_ menu: NSMenu) {
        let sc = sub("Tema", in: menu)
        for t in Theme.shown { add(t.title, #selector(setScene), t.id, on: scene == t.id, to: sc) }
        sc.addItem(.separator()); add("Criar tema", #selector(newTheme), to: sc); add("Abrir tema", #selector(openTheme), to: sc)
        let mo = sub("Exibição", in: menu)
        for (t, v) in [("Janela", "janela"), ("Tela cheia", "cheia"), ("Papel de parede (atrás dos ícones)", "fundo")] { add(t, #selector(setMode), v, on: mode == v, to: mo) }
        mo.addItem(.separator()); add("Papel de parede só com música", #selector(toggleAmbient), on: ambient, to: mo)
        add("Letra na parede", #selector(toggleWords), on: prefs.bool(forKey: "letra"), to: menu)
        if mode != "fundo" { add("Mostrar o relógio agora", #selector(restNow), to: menu) }
        let mon = sub("Monitor", in: menu), current = targetScreen().uuid
        for s in NSScreen.screens { add("\(s.localizedName) (\(Int(s.frame.width))×\(Int(s.frame.height)))", #selector(setScreen), s.uuid, on: s.uuid == current, to: mon) }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        func crackle() { add("Chiado de vinil", #selector(toggleCrackle), on: prefs.bool(forKey: "crackle"), to: menu) }
        switch menu.title {
        case tr("Reprodução"):
            playback(menu, keys: true); menu.addItem(.separator()); crackle(); sources(menu)
        case tr("Visual"):
            add(mode == "cheia" ? "Sair da tela cheia" : "Tela cheia", #selector(toggleFull), key: "f", mods: [.command, .control], to: menu); wallItem(menu)
            add("Próximo monitor", #selector(nextScreen), key: "m", mods: [.command, .shift], to: menu)
            menu.addItem(.separator()); looks(menu)
        default:
            if updater.step == .ready { add("Atualização disponível", #selector(update), to: menu); menu.addItem(.separator()) }
            playback(menu); menu.addItem(.separator()); wallItem(menu)
            add(window?.isVisible == true ? "Esconder" : "Mostrar", #selector(toggle), to: menu)
            sources(menu); looks(menu); menu.addItem(.separator()); crackle()
            add("Abrir ao iniciar o Mac", #selector(toggleLogin), on: SMAppService.mainApp.status == .enabled, to: menu)
            menu.addItem(.separator())
            add("Escolher app de música…", #selector(chooseApp), to: menu)
            if account.on { add("Sair da conta do Spotify", #selector(logOut), to: menu) }
            add("Ajustes…", #selector(openSettings), key: ",", to: menu)
            menu.addItem(withTitle: tr("Sair"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        }
    }

    @objc func control(_ i: NSMenuItem) {
        switch i.representedObject as? String { case "next": player.send(.next); case "previous": player.send(.previous); default: player.send(.playpause) }
    }
    @objc func setSource(_ i: NSMenuItem) { prefs.set(i.representedObject, forKey: "source"); player.refresh(force: true) }
    @objc func toggle() { if window?.isVisible == true { dismissed = true; window?.orderOut(nil); configure() } else { show() } }
    @objc func closeWindow() { if NSApp.keyWindow === window { window?.orderOut(nil); configure() } else { NSApp.keyWindow?.performClose(nil) } }
    @objc func setScene(_ i: NSMenuItem) { prefs.set(i.representedObject, forKey: "scene"); configure() }
    @objc func setMode(_ i: NSMenuItem) { let v = i.representedObject as? String; if v == mode { return }; if v == "fundo" { return enterWall() }; transition { self.prefs.set(v, forKey: "mode") } }

    // MARK: Outside themes

    @objc func newTheme() { Studio.show() }
    func editTheme(_ id: String) { if let p = Craft.theme(id)?.pack { Studio.show(p) } }
    func removeTheme(_ id: String) {
        guard let t = Craft.theme(id), let p = t.pack else { return }
        let a = NSAlert(); a.messageText = tr("Mover o tema “%@” para o Lixo?", t.name); a.addButton(withTitle: tr("Mover para o Lixo")); a.addButton(withTitle: tr("Cancelar"))
        guard a.runModal() == .alertFirstButtonReturn else { return }; if scene == id { prefs.set("auto", forKey: "scene") }; Craft.remove(p.id); configure()
    }
    @objc func openTheme() {
        let o = NSOpenPanel(); o.canChooseDirectories = true; o.allowedContentTypes = [UTType(filenameExtension: Pack.ext), .zip].compactMap { $0 }; o.message = tr("Escolha um arquivo .disckotheme ou a pasta de um tema.")
        NSApp.activate(ignoringOtherApps: true); if o.runModal() == .OK, let u = o.url { offer(u) }
    }
    /// Dois cliques num .disckotheme.
    func application(_ a: NSApplication, open urls: [URL]) { DispatchQueue.main.async { for u in urls.prefix(5) where u.isFileURL { self.offer(u) } } } // at launch, waits for the room to exist
    /// Shows whose theme it is before installing. The photo only opens after being checked.
    private func offer(_ u: URL) {
        let a = NSAlert(); var dir: ObjCBool = false; _ = FileManager.default.fileExists(atPath: u.path, isDirectory: &dir)
        do {
            let p = try Pack(u), old = Craft.list.first { $0.id == p.id }; var about = [p.author.isEmpty ? tr("Sem autor") : tr("Por %@", p.author), p.license.isEmpty ? tr("Sem licença informada") : p.license]
            if let old { about.append(tr("Troca o tema “%@”, que você já tem.", old.name)) }
            a.messageText = tr("Instalar o tema “%@”?", p.name); a.informativeText = about.joined(separator: "\n"); a.addButton(withTitle: tr("Instalar e usar")); a.addButton(withTitle: tr("Cancelar")); if dir.boolValue { a.addButton(withTitle: tr("Abrir no editor")) }
            if dir.boolValue, let i = Craft.thumb(p) { a.icon = NSImage(cgImage: i, size: .zero) }
            NSApp.activate(ignoringOtherApps: true)
            switch a.runModal() {
            case .alertFirstButtonReturn: prefs.set("tema:" + (try Craft.install(u)).id, forKey: "scene"); configure(); view.panel?.fill()
            case .alertThirdButtonReturn: Studio.show(p)
            default: break
            }
        } catch { let e = NSAlert(); e.messageText = tr("Esse tema não pôde ser aberto"); e.informativeText = error.localizedDescription; e.runModal() }
    }
    @objc func setScreen(_ i: NSMenuItem) { if let v = i.representedObject as? String { move(to: v) } }
    @objc func toggleCrackle() { prefs.set(!prefs.bool(forKey: "crackle"), forKey: "crackle"); configure() }
    @objc func restNow() { if window?.isVisible != true { place() }; view.restNow() }
    @objc func toggleWords() { prefs.set(!prefs.bool(forKey: "letra"), forKey: "letra"); configure() }
    @objc func search() { front { self.view.openLibrary(search: true) } }
    /// The welcome and settings live in the room: it has to be in front and take the mouse.
    private func front(_ then: @escaping () -> Void) {
        if mode == "fundo" { transition { self.prefs.set("janela", forKey: "mode") }; DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { self.show(); then() } } else { show(); then() }
    }
    private func intro(_ p: Intro.Page) { front { self.view.openIntro(self, p); self.introMoved() } }
    @objc func openConnect() { intro(.guide(Account.fromSpotifast == nil ? 1 : 0)) }
    @objc func chooseApp() { intro(.apps) }
    func setLanguage(_ id: String) {
        prefs.set(id, forKey: "idioma"); Tongue.reload()
        NSApp.mainMenu = mainMenu(); showUpdate(); playlists.forget(); view.retell(); player.refresh(force: true)
    }
    @objc func replay() { intro(.hello) }
    @objc func logOut() { account.disconnect(); intro(.apps) }
    /// In full screen the welcome covers the Mac's bar; in the guide it goes back to normal, because the browser opens on top.
    func introMoved() {
        guard let i = view.intro else { return }
        var guide = false; if case .guide = i.page { guide = true }
        window?.level = mode == "cheia" && !guide ? .statusBar : mode == "fundo" ? window!.level : .normal; configure()
    }
    func introLeft() { prefs.set(true, forKey: "escolheu"); if mode != "fundo" { window?.level = .normal }; configure() }
    func setPlayer(_ id: String) { prefs.set(id, forKey: "source"); player.refresh(force: true) }
    func validateMenuItem(_ i: NSMenuItem) -> Bool { i.action == #selector(logOut) ? account.on : true }
    @objc func openSettings() { front { self.view.openPanel(self) } }
    @objc func toggleLogin() {
        do { if SMAppService.mainApp.status == .enabled { try SMAppService.mainApp.unregister() } else { try SMAppService.mainApp.register() } }
        catch { NSAlert(error: error).runModal() }
    }
}

