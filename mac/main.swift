import AppKit

// MARK: - Test mode: Discko --snapshot output.png width height scene [idle]

/// Window behind the wallpaper, photographed by itself. Neither shows up nor steals focus.
final class Snapshot: NSObject, NSApplicationDelegate {
    let a = CommandLine.arguments, env = ProcessInfo.processInfo.environment
    var win: NSWindow!
    func applicationDidFinishLaunching(_ n: Notification) {
        let r = NSRect(x: Double(env["DISCKO_X"] ?? "0")!, y: 0, width: Double(a[3])!, height: Double(a[4])!), view = SceneView(frame: NSRect(origin: .zero, size: r.size))
        win = NSWindow(contentRect: r, styleMask: .borderless, backing: .buffered, defer: false)
        win.level = .init(Int(CGWindowLevelForKey(.desktopWindow)) - 1); win.ignoresMouseEvents = true
        win.contentView = view; win.setFrame(r, display: true); win.orderFront(nil)
        var scene = a[5]
        if scene.contains("/") { do { Craft.draft = Theme(try Pack(folder: URL(fileURLWithPath: scene))); scene = Craft.draft!.id } catch { print(error.localizedDescription); exit(1) } } // a theme's folder
        // DISCKO_DECOR="deck=verde wood=clara air=neve bright=-60 warm=40"
        for kv in (env["DISCKO_DECOR"] ?? "").split(separator: " ").map({ $0.split(separator: "=").map(String.init) }) where kv.count == 2 {
            switch kv[0] { case "deck": view.taste.decor.deck = kv[1]; case "wood": view.taste.decor.wood = kv[1]; case "air": view.taste.decor.air = kv[1]
            case "bright": view.taste.decor.bright = Int(kv[1]) ?? 0; case "warm": view.taste.decor.warm = Int(kv[1]) ?? 0; default: break }
        }
        if let d = env["DISCKO_DOCK"]?.split(separator: ",").compactMap({ Double($0) }), d.count == 4 { view.wall(NSEdgeInsets(top: d[0], left: d[1], bottom: d[2], right: d[3])) } // wallpaper: what the menu bar and the Dock cover
        view.configure(scene: scene, choice: scene, crackle: false, full: true, displays: [])
        if a.count <= 6 {
            view.update(["status": "track", "playing": true, "key": "x", "title": "Fim de Tarde", "artist": "Banda Exemplo", "album": "Maré Alta", "duration": 240000,
                         "position": 110000, "volume": 62, "shuffle": true, "repeat": "off", "liked": true, "art": env["DISCKO_ART"] ?? "", "app": "Spotifast"])
            if let f = env["DISCKO_SHELF"], let d = FileManager.default.contents(atPath: f), let l = try? JSONSerialization.jsonObject(with: d) as? [Info] { view.setShelf(l) }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 3.5) { view.settle(); if let l = self.env["DISCKO_LYRICS"] { l.contains("|") ? view.recite(l.components(separatedBy: "|")) : view.sample(Craft.lyrics) }; if self.env["DISCKO_PAUSED"] != nil { view.freeze() }; if self.env["DISCKO_REST"] != nil { view.restNow() } }
        DispatchQueue.main.asyncAfter(deadline: .now() + (env["DISCKO_WAIT"].flatMap(Double.init) ?? (env["DISCKO_REST"] != nil ? 9 : 5))) {
            typealias Shot = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
            guard let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"),
                  let img = unsafeBitCast(f, to: Shot.self)(.null, 8, UInt32(self.win.windowNumber), 1)?.takeRetainedValue(),
                  let png = NSBitmapImageRep(cgImage: img).representation(using: .png, properties: [:]) else { print("failed"); exit(1) }
            try! png.write(to: URL(fileURLWithPath: self.a[2])); exit(0)
        }
    }
}

let app = NSApplication.shared
if CommandLine.arguments.dropFirst().first == "--snapshot", CommandLine.arguments.count < 6 { print("usage: --snapshot output.png width height scene"); exit(2) } // without this, it would open the whole app
if let code = Trial.run(CommandLine.arguments) { exit(code) }
let delegate: NSApplicationDelegate = CommandLine.arguments.count > 5 && CommandLine.arguments[1] == "--snapshot" ? Snapshot() : CommandLine.arguments.count > 5 && CommandLine.arguments[1] == "--editor-shot" ? StudioShot() : App()
app.delegate = delegate
app.setActivationPolicy(delegate is App ? .regular : .accessory)
app.run()
