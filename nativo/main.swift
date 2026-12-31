import AppKit

// MARK: - Modo de teste: Discko --snapshot saida.png largura altura cena [idle]

/// Janela atrás do papel de parede, fotografada por ela mesma. Não aparece nem rouba foco.
final class Snapshot: NSObject, NSApplicationDelegate {
    let a = CommandLine.arguments, env = ProcessInfo.processInfo.environment
    var win: NSWindow!
    func applicationDidFinishLaunching(_ n: Notification) {
        let r = NSRect(x: Double(env["DISCKO_X"] ?? "0")!, y: 0, width: Double(a[3])!, height: Double(a[4])!), view = SceneView(frame: NSRect(origin: .zero, size: r.size))
        win = NSWindow(contentRect: r, styleMask: .borderless, backing: .buffered, defer: false)
        win.level = .init(Int(CGWindowLevelForKey(.desktopWindow)) - 1); win.ignoresMouseEvents = true
        win.contentView = view; win.setFrame(r, display: true); win.orderFront(nil)
        var scene = a[5]
        if scene.contains("/") { do { Craft.draft = Theme(try Pack(folder: URL(fileURLWithPath: scene))); scene = Craft.draft!.id } catch { print(error.localizedDescription); exit(1) } } // a pasta de um tema
        view.configure(scene: scene, choice: scene, crackle: false, full: true, displays: [])
        if a.count <= 6 {
            view.update(["status": "track", "playing": true, "key": "x", "title": "Fim de Tarde", "artist": "Banda Exemplo", "album": "Maré Alta", "duration": 240000,
                         "position": 110000, "volume": 62, "shuffle": true, "repeat": "off", "liked": true, "art": env["DISCKO_ART"] ?? "", "app": "Spotifast"])
            if let f = env["DISCKO_SHELF"], let d = FileManager.default.contents(atPath: f), let l = try? JSONSerialization.jsonObject(with: d) as? [Info] { view.setShelf(l) }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 3.5) { view.settle(); if self.env["DISCKO_LETRA"] != nil { view.sample(Craft.lyrics) }; if self.env["DISCKO_PARADO"] != nil { view.freeze() }; if self.env["DISCKO_REST"] != nil { view.restNow() } }
        DispatchQueue.main.asyncAfter(deadline: .now() + (env["DISCKO_REST"] != nil ? 9 : 5)) {
            typealias Shot = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
            guard let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"),
                  let img = unsafeBitCast(f, to: Shot.self)(.null, 8, UInt32(self.win.windowNumber), 1)?.takeRetainedValue(),
                  let png = NSBitmapImageRep(cgImage: img).representation(using: .png, properties: [:]) else { print("falhou"); exit(1) }
            try! png.write(to: URL(fileURLWithPath: self.a[2])); exit(0)
        }
    }
}

let app = NSApplication.shared
if let code = Trial.run(CommandLine.arguments) { exit(code) }
let delegate: NSApplicationDelegate = CommandLine.arguments.count > 5 && CommandLine.arguments[1] == "--snapshot" ? Snapshot() : CommandLine.arguments.count > 5 && CommandLine.arguments[1] == "--editor-shot" ? StudioShot() : App()
app.delegate = delegate
app.setActivationPolicy(delegate is App ? .regular : .accessory)
app.run()
