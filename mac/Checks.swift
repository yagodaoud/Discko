import AppKit

// MARK: - Theme command line: check, export one of the app's scenes and prove that the format draws the same

enum Trial {
    /// nil: not for us, the app opens normally.
    static func run(_ a: [String]) -> Int32? {
        guard a.count > 1 else { return nil }
        switch a[1] {
        case "--theme-check": // Discko --theme-check a.disckotheme folder… ; exits with 1 if any has a problem
            var bad: Int32 = 0
            for p in a.dropFirst(2) { do { let t = try Pack(URL(fileURLWithPath: p)); print("ok   \(p): \(t.name) (\(t.id))") } catch { bad = 1; print("error \(p): \(error.localizedDescription)") } }
            return bad
        case "--theme-export" where a.count == 4: // Discko --theme-export noite output (folder or .disckotheme)
            let t = Theme.of(a[2]), u = URL(fileURLWithPath: a[3]), p = Pack(scene: t, id: "discko-" + t.id)
            do { u.pathExtension == Pack.ext ? try Craft.export(p, to: u, Pack.stock(t)) : try Pack.write(p.bundle(Pack.stock(t)), to: u) } catch { print(error.localizedDescription); return 1 }
            return 0
        case "--theme-pack" where a.count == 4: // Discko --theme-pack folder output.disckotheme
            do { let u = URL(fileURLWithPath: a[2]), p = try Pack(folder: u); try Craft.export(p, to: URL(fileURLWithPath: a[3])) { try Pack.slurp(u.appendingPathComponent($0), Zip.each, $0)! } } catch { print(error.localizedDescription); return 1 }
            return 0
        case "--theme-install" where a.count == 3: // Discko --theme-install a.disckotheme (or folder)
            do { let p = try Craft.install(URL(fileURLWithPath: a[2])); print(p.home?.path ?? "") } catch { print(error.localizedDescription); return 1 }
            return 0
        case "--theme-guide" where a.count == 4: // Discko --theme-guide wide guide.png
            guard let i = Guide.image(tall: a[2] == "tall", count: a[2].hasPrefix("wide") ? Int(a[2].dropFirst(4)) ?? 4 : 3), let d = NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:]) else { return 1 }
            try? d.write(to: URL(fileURLWithPath: a[3])); return 0
        case "--theme-prompt" where a.count >= 3: print(Order(idea: a[2], tall: a.contains("tall")).text); return 0
        case "--theme-new" where a.count == 4: // Discko --theme-new photo.png folder : what the editor does when it receives a photo
            do {
                var d = try Picture.bring(Data(contentsOf: URL(fileURLWithPath: a[2]))); let i = CGImageSourceCreateImageAtIndex(CGImageSourceCreateWithData(d as CFData, nil)!, 0, nil)!
                var l = Layout.fresh(CGSize(width: i.width, height: i.height)); if let c = l.read(i), let j = c.image { d = try Picture.jpeg(j); print("colors: \(c.shelf.count) on the shelf, record \(c.record != nil), base \(c.post != nil)") }; var p = Pack(); p.id = "test-new"; p.name = "Test"; if l.tall { p.tall = l.tidy } else { p.wide = l.tidy }
                try Pack.write(p.bundle { _ in d }, to: URL(fileURLWithPath: a[3])); print("paper \(l.blank), shelf \(l.shelfBlank), painted vinyl \(l.disc.painted), k \(l.disc.k)"); return 0
            } catch { print(error.localizedDescription); return 1 }
        case "--theme-snap" where a.count == 4: // Discko --theme-snap folder output : snaps the covers to the edge of the paper, leaving the rest alone
            do {
                let u = URL(fileURLWithPath: a[2]); var p = try Pack(folder: u)
                for w in [\Pack.wide, \Pack.tall] { guard var l = p[keyPath: w], let i = Picture.open(u.appendingPathComponent(l.image)), let s = Pixels(i, l.W) else { continue }
                    if l.blank { print("cover", s.hug(l.sleeve) as Any); l.sleeve = s.hug(l.sleeve) ?? l.sleeve }; if l.shelfBlank { l.shelf = l.shelf.map { q in let n = s.hug(q); print("shelf", n as Any); return n ?? q } }; p[keyPath: w] = l.tidy }
                try Pack.write(p.bundle { try Pack.slurp(u.appendingPathComponent($0), Zip.each, $0)! }, to: URL(fileURLWithPath: a[3])); return 0
            } catch { print(error.localizedDescription); return 1 }
        case "--theme-whole" where a.count == 4: // Discko --theme-whole folder output : extends the 16:9 photo to the MacBook screen
            do {
                var p = try Pack(folder: URL(fileURLWithPath: a[2])); guard var l = p.wide, let i = Picture.open(URL(fileURLWithPath: a[2]).appendingPathComponent(l.image)), let (n, c) = l.whole(i) else { print("nothing to do"); return 1 }
                l = n; l.image = "wide.jpg"; p.wide = l.tidy; let j = try Picture.jpeg(c), u = URL(fileURLWithPath: a[2])
                try Pack.write(p.bundle { $0 == "wide.jpg" ? j : try Pack.slurp(u.appendingPathComponent($0), Zip.each, $0)! }, to: URL(fileURLWithPath: a[3])); return 0
            } catch { print(error.localizedDescription); return 1 }
        case "--theme-fit": return fit()
        case "--theme-proof": return proof()
        default: return nil
        }
    }

    /// Knocks the pieces of the app's photos out of place and sees whether snapping brings them back.
    private static func fit() -> Int32 {
        var bad: Int32 = 0
        func far(_ a: CGPoint, _ b: CGPoint) -> CGFloat { hypot(a.x - b.x, a.y - b.y) }
        for t in ["morning", "night", "rain"] { for c in [Camera.wide, .tall] {
            let good = Layout(c, image: "x.webp"), i = CGImageSourceCreateImageAtIndex(photo("\(c.name)-\(t)")!, 0, nil)!, s = Sense(i, good)!
            let q = good.sleeve.enumerated().map { CGPoint(x: $0.element.x + [22, -18, 25, -12][$0.offset], y: $0.element.y + [-20, 24, 15, -22][$0.offset]) }, back = s.snap(q)
            let o = good.disc.oval, r = s.snap(Oval(c: CGPoint(x: o.c.x + 14, y: o.c.y - 9), w: o.w * 1.05, low: CGPoint(x: o.low.x + 8, y: o.low.y * 0.92))), d = r.map { Disc($0, k: s.pin($0), in: good.size) }
            let e1 = back.map { zip($0, good.sleeve).map(far).max()! } ?? 999, e2 = r.map { max(far($0.left, o.left), far($0.right, o.right), far($0.top, o.top), far($0.bottom, o.bottom)) } ?? 999, e3 = d.map { far(CGPoint(x: $0.cx, y: $0.cy), CGPoint(x: good.disc.cx, y: good.disc.cy)) } ?? 999
            let exact = Disc(o, k: good.disc.k, in: good.size)
            print(String(format: "%@ %@: cover off by %.1f px, record %.1f px, pin %.1f px (k %.3f, measured %.3f); round trip a %.4f b %.4f; rise %.0f, measured %.0f; vinyl %@ paper %@", t, c.name, e1, e2, e3, d?.k ?? -1, good.disc.k, exact.a - good.disc.a, exact.b - good.disc.b, exact.e, good.disc.e, "\(s.vinyl(good.disc))", "\(s.paper(good.sleeve))"))
            if e1 > 20 || e2 > 32 || e3 > 4 { bad = 1 } // it's a starting point: the person checks and adjusts with the handles
        } }
        return bad
    }

    /// Every piece of every scene, drawn with the app's own numbers and with the theme read back from disk, byte by byte.
    private static func proof() -> Int32 {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("discko-proof-\(getpid())"); defer { try? FileManager.default.removeItem(at: dir) }
        func bytes(_ s: IOSurface?) -> Data { guard let s else { return Data() }; s.lock(options: .readOnly, seed: nil); defer { s.unlock(options: .readOnly, seed: nil) }; return Data((0..<s.height).flatMap { UnsafeRawBufferPointer(start: s.baseAddress + $0 * s.bytesPerRow, count: s.width * 4) }) }
        let card = Card(title: "Fim de Tarde", artist: "Banda Exemplo", album: "Maré Alta"), art = Craft.sample("amostra:0"); var pieces = 0, wrong = 0
        do { for t in Theme.all.dropFirst(2) where ["morning", "night", "rain"].contains(t.photo) {
            let pack = dir.appendingPathComponent(t.id + ".disckotheme"), u = dir.appendingPathComponent(t.id)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            try Craft.export(Pack(scene: t, id: "discko-" + t.id), to: pack, Pack.stock(t)); let z = try Zip(Data(contentsOf: pack)); let p = try Pack(zip: z); try Pack.write(p.bundle { try z.read($0)! }, to: u)
            let back = Theme(try Pack(folder: u))
            for (tall, size, sc) in [(false, CGSize(width: 1280, height: 720), 2), (false, CGSize(width: 1111, height: 800), 1), (true, CGSize(width: 540, height: 960), 2), (true, CGSize(width: 700, height: 777), 1)] as [(Bool, CGSize, CGFloat)] {
                func draw(_ t: Theme) -> [(String, Data)] {
                    let c = t.camera(tall: tall), k = max(size.width / c.W, size.height / c.H), o = CGPoint(x: (size.width - c.W * k) / 2, y: (size.height - c.H * k) * 0.62)
                    let plate = Plate(c, t.photo, t.palette, Decor(), w: Int(size.width * sc), h: Int(size.height * sc), crop: CGRect(x: o.x * sc, y: o.y * sc, width: c.W * k * sc, height: c.H * k * sc))!, p = Painter(cam: c, plate: plate, k: k, origin: o, scale: sc, scene: t.photo, bright: 0), arm = Arm(c)
                    var out = [("photo", bytes(plate.surface)), ("cover", bytes(p.cover(art, c.sleeve, card: card)?.0)), ("record", bytes(p.disc(art))), ("pin", bytes(p.spindle()?.0)), ("lyrics", Data("\(c.wall)\(c.lamp)\(p.words(on: c.sleeve, card))\(t.air)".utf8)), ("extra", bytes(p.platter()?.0) + bytes(p.foreground()))]
                    for (i, q) in c.shelf.enumerated() { out.append(("shelf \(i)", bytes(p.cover(art, q)?.0))) }
                    for r in [0.45, 0.7, 0.95, 1.15] as [CGFloat] { for h in [0, 1] as [CGFloat] { out.append(("arm \(r) \(h)", bytes(arm.paint(angle: arm.angle(radius: r), raised: h, px: p.px, scene: t.photo)?.0))) } }
                    return out
                }
                let was = draw(t), now = draw(back)
                for (x, y) in zip(was, now) { pieces += 1; if x.1 != y.1 { wrong += 1; print("different: \(t.id) \(tall ? "portrait" : "landscape") \(Int(size.width))×\(Int(size.height)): \(x.0), \(x.1.count) and \(y.1.count) bytes, \(zip(x.1, y.1).filter { $0 != $1 }.count) changed") } }
                if was.count != now.count { wrong += 1 }
            }
        } } catch { print(error.localizedDescription); return 1 }
        print("\(pieces) pieces compared, \(wrong) different"); return wrong == 0 ? 0 : 1
    }
    private static func zip2<A: Sequence, B: Sequence>(_ a: A, _ b: B) -> Zip2Sequence<A, B> { zip(a, b) }
}

/// Discko --editor-shot output.png photo-or-folder step piece [x,y>x,y …] : the editor behind the wallpaper, with fake drags in theme pixels.
final class StudioShot: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ n: Notification) {
        if CommandLine.arguments[3] == "settings" { return settings() }
        let a = CommandLine.arguments, u = URL(fileURLWithPath: a[3]); var dir: ObjCBool = false; _ = FileManager.default.fileExists(atPath: a[3], isDirectory: &dir)
        do {
            let s = Studio(try Craft.stock.first { $0.id == a[3] } ?? (dir.boolValue ? Pack(folder: u) : Pack())); Studio.open = s
            s.win.level = .init(Int(CGWindowLevelForKey(.desktopWindow)) - 1); s.win.ignoresMouseEvents = true; s.win.orderFront(nil)
            if !dir.boolValue, a[3] != "-", !a[3].hasPrefix("discko-") { s.take(try Data(contentsOf: u)) }
            func after(_ t: Double, _ f: @escaping () -> Void) { DispatchQueue.main.asyncAfter(deadline: .now() + t, execute: f) }
            after(1.5) {
                s.show(step: Int(a[4])!, part: Part(rawValue: a[5]) ?? .record)
                for (i, d) in a.dropFirst(6).prefix(while: { !$0.hasPrefix("-") }).enumerated() { after(Double(i) * 0.4 + 0.3) {
                    if d == "snap" { return s.snap() }; if d == "export" { s.export(); return print("sheet", s.win.attachedSheet.map { String(describing: type(of: $0)) } ?? "none", "button", s.shares) }; if d == "whole" { return s.whole() }; if d == "undo" { return s.undo(true) }; if d.hasPrefix("look:") { return s.look(Int(d.dropFirst(5))!) }; if d == "tab" { return s.tabs() }; if d == "paste" { let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0, windowNumber: s.win.windowNumber, context: nil, characters: "v", charactersIgnoringModifiers: "v", isARepeat: false, keyCode: 9)!; print("colou", s.win.performKeyEquivalent(with: e), s.now != nil); return }; if d.hasPrefix("board:") { Studio.board.clearContents(); Studio.board.setData(try! Data(contentsOf: URL(fileURLWithPath: String(d.dropFirst(6)))), forType: .png); return }; if d.hasPrefix("ink:") { s.change(keep: true) { $0.pack.ink = Int(d.dropFirst(4), radix: 16) }; return }; if d.hasPrefix("step:") { return s.go(Int(d.dropFirst(5))!) }; if d == "undo" { return s.undo(true) }; if d == "draw" { s.drawing = []; return }
                    if d.hasPrefix("save:") { s.pack.name = String(d.dropFirst(5)); print("saved", s.save(use: false), s.pack.id); return }
                    let p = d.split(separator: ">").map { $0.split(separator: ",").map { Double($0)! } }; for (j, x) in p.enumerated() { s.poke(x[0], x[1], j == 0 ? .leftMouseDown : .leftMouseDragged) }; let e = p.last!; s.poke(e[0], e[1], .leftMouseUp)
                } }
                after(Double(a.count) * 0.4 + 2) { Studio.photograph(s.win, a[2]); exit(0) }
            }
        } catch { print(error.localizedDescription); exit(1) }
    }
    /// Discko --editor-shot output.png settings 0 0 : the Settings with the installed themes. The app neither plays nor looks for music.
    private var app: App?
    private func settings() {
        Craft.reload(); let a = App(), w = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 348, height: 1000), styleMask: .borderless, backing: .buffered, defer: false); app = a
        w.level = .init(Int(CGWindowLevelForKey(.desktopWindow)) - 1); w.ignoresMouseEvents = true; w.backgroundColor = NSColor(white: 0.12, alpha: 1); w.contentView = Panel(a, height: 1000) {}; w.orderFront(nil)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { Studio.photograph(w, CommandLine.arguments[2]); exit(0) }
    }
}
extension Studio {
    /// Presses Tab from the first field on and reports where it went.
    func tabs() {
        func all(_ v: NSView) -> [NSTextField] { v.subviews.flatMap { all($0) } + ((v as? NSTextField)?.isEditable == true ? [v as! NSTextField] : []) }
        guard let f = win.contentView.flatMap({ all($0).first { $0.tag == 1 } }) else { return print("no fields") }; win.makeFirstResponder(f); var way = [f.tag]
        for _ in 0..<3 { (win.firstResponder as? NSTextView)?.insertTab(nil); way.append(((win.firstResponder as? NSTextView)?.delegate as? NSTextField)?.tag ?? -1) }; print("tab", way)
    }
    func show(step n: Int, part p: Part) { go(n); part = p }
    func poke(_ x: Double, _ y: Double, _ t: NSEvent.EventType) {
        guard let l = now, let m = win.contentView.flatMap({ find($0) }) else { return }; let k = m.bounds.width / l.W, p = m.convert(CGPoint(x: x * k, y: y * k), to: nil)
        guard let e = NSEvent.mouseEvent(with: t, location: p, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: win.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { return }
        switch t { case .leftMouseDown: m.mouseDown(with: e); case .leftMouseUp: m.mouseUp(with: e); default: m.mouseDragged(with: e) }
    }
    private func find(_ v: NSView) -> Marks? { v as? Marks ?? v.subviews.lazy.compactMap { self.find($0) }.first }
    static func photograph(_ win: NSWindow, _ path: String) {
        typealias Shot = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        guard let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"), let i = unsafeBitCast(f, to: Shot.self)(.null, 8, UInt32(win.windowNumber), 1)?.takeRetainedValue() else { return print("failed") }
        try? NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
    }
}
