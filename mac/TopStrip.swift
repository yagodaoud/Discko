import AppKit

/// Continuation of the room above the menu bar, with a discreet clock. Copies what the scene draws.
final class TopView: NSView {
    let plates = Still(), weather = Still(), air = Air(), dusk = Still(), time = Still()
    private var said = "", minute = 0
    override var isFlipped: Bool { true }
    override init(frame: NSRect) {
        super.init(frame: frame); wantsLayer = true; layer?.masksToBounds = true
        dusk.opacity = 0; weather.isHidden = true
        for l in [plates, weather, air, dusk, time] { layer?.addSublayer(l) }
    }
    required init?(coder: NSCoder) { nil }
    func tell(force: Bool = false) {
        let m = Int(Date().timeIntervalSince1970 / 60); guard m != minute || force else { return } // the text only changes from minute to minute
        let f = DateFormatter(); f.locale = Tongue.locale; f.setLocalizedDateFormatFromTemplate("EEE d MMM"); let day = f.string(from: Date()).replacingOccurrences(of: ".", with: "")
        f.dateFormat = Tongue.hour; let now = day + "   " + f.string(from: Date())
        guard now != said || force, bounds.width > 1 else { return }
        said = now; minute = m
        let t = NSAttributedString(string: now, attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: 13, weight: .medium), .foregroundColor: NSColor(srgbRed: 1, green: 0.96, blue: 0.9, alpha: 0.78)]), z = t.size(), sc = window?.backingScaleFactor ?? 2
        let size = CGSize(width: ceil(z.width), height: ceil(z.height))
        time.contents = sheet(Int(size.width * sc), Int(size.height * sc)) { c in
            c.scaleBy(x: sc, y: sc); let old = NSGraphicsContext.current; NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true); t.draw(at: .zero); NSGraphicsContext.current = old
        }
        // the macOS microphone/camera dot stays clear on the right
        time.frame = CGRect(x: (bounds.width - size.width - 32).rounded(), y: ((bounds.height - 4 - size.height) / 2).rounded(), width: size.width, height: size.height)
    }
}

/// Thin window above the menu bar. Goes away when the mouse reaches the top or another window takes the screen.
final class TopStrip {
    private var window: NSWindow?, timer: Timer?, ears: [Any] = [], brisk = false, mouse = NSPoint.zero, moved = 0.0, checked = 0.0, near = 0.0, crowded = false, shown = false
    private weak var room: NSWindow?
    private let view: TopView
    init(_ v: TopView) { view = v }

    func follow(_ w: NSWindow?, on: Bool) {
        guard on, let w, let s = w.screen else { return stop() }
        let h = s.frame.maxY - s.visibleFrame.maxY
        guard h > 4, h < 60 else { return stop() } // menu bar already hidden
        let f = CGRect(x: s.frame.minX, y: s.frame.maxY - h - 4, width: s.frame.width, height: h + 4) // also covers the bar's shadow
        room = w
        if window == nil {
            let n = NSWindow(contentRect: f, styleMask: .borderless, backing: .buffered, defer: false)
            n.isReleasedWhenClosed = false; n.level = .statusBar; n.ignoresMouseEvents = true; n.backgroundColor = .clear; n.isOpaque = false; n.hasShadow = false; n.alphaValue = 0
            n.collectionBehavior = [.ignoresCycle, .transient]; n.contentView = view; window = n; shown = false
        }
        if window?.frame != f { window?.setFrame(f, display: true); view.tell(force: true) }
        if timer == nil {
            pace(true)
        }
        checked = 0; look()
    }
    /// With the mouse moving it looks several times a second; with it still, once, and the first movement wakes it.
    /// Mouse notifications are only on at that moment: they arrive by the hundreds per second.
    private func pace(_ fast: Bool) {
        guard timer == nil || fast != brisk else { return }
        brisk = fast; timer?.invalidate()
        let t = Timer(timeInterval: fast ? 0.15 : 1, repeats: true) { [weak self] _ in self?.look() }
        t.tolerance = fast ? 0.05 : 0.3; RunLoop.main.add(t, forMode: .common); timer = t
        ears.forEach(NSEvent.removeMonitor); ears = []
        if fast { return }
        let kinds: NSEvent.EventTypeMask = [.mouseMoved, .leftMouseDragged]
        ears = [NSEvent.addGlobalMonitorForEvents(matching: kinds) { [weak self] _ in self?.stirred() },
                NSEvent.addLocalMonitorForEvents(matching: kinds) { [weak self] e in self?.stirred(); return e }].compactMap { $0 }
    }
    private func stirred() { if !brisk, timer != nil { moved = CACurrentMediaTime(); pace(true) } }
    private func stop() { timer?.invalidate(); timer = nil; ears.forEach(NSEvent.removeMonitor); ears = []; window?.orderOut(nil); window?.contentView = nil; window = nil; shown = false }

    private func look() {
        guard let window, let room else { return stop() }
        let m = NSEvent.mouseLocation, f = window.frame, t = CACurrentMediaTime(), seen = room.isVisible && room.occlusionState.contains(.visible)
        if m != mouse { mouse = m; moved = t }
        pace(t - moved < 2)
        if seen, t - checked > 0.95 { checked = t; crowded = busy(room) }
        if f.insetBy(dx: 0, dy: -3).contains(m) || (f.minX...f.maxX).contains(m.x) && m.y >= f.maxY - 1 && m.y <= f.maxY + 2 { near = t }
        let want = !crowded && t - near > 0.7 && seen && room.alphaValue > 0.5
        if want { view.tell() }
        guard want != shown else { return }
        shown = want
        if want { window.orderFrontRegardless() }
        NSAnimationContext.runAnimationGroup({ $0.duration = want ? 0.35 : 0.12; window.animator().alphaValue = want ? 1 : 0 }, completionHandler: { [weak self] in if let self, !shown { self.window?.orderOut(nil) } })
    }
    /// Another window touching the menu bar: then the bar is its own, not the room's.
    private func busy(_ room: NSWindow) -> Bool {
        guard let all = CGWindowListCopyWindowInfo([.optionOnScreenAboveWindow, .excludeDesktopElements], CGWindowID(room.windowNumber)) as? [Info], let first = NSScreen.screens.first, let window else { return false }
        let y = first.frame.maxY - window.frame.minY, f = window.frame // in coordinates with the origin at the top
        return all.contains { w in
            guard w["kCGWindowLayer"] as? Int == 0, (w["kCGWindowAlpha"] as? Double ?? 1) > 0.1, let d = w["kCGWindowBounds"], let b = CGRect(dictionaryRepresentation: d as! CFDictionary) else { return false }
            return b.minY <= y + 12 && b.maxY > y && min(b.maxX, f.maxX) - max(b.minX, f.minX) > f.width * 0.5
        }
    }
}
