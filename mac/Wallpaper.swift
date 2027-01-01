import AppKit
import IOKit.ps

// MARK: - Wallpaper: the room as the desktop background, behind the icons and the Dock

/// How much the room may move.
enum Calm: Int { case full, battery, low, still }

/// Checks whether the room is visible and how power is doing. Only works in wallpaper mode.
final class Backdrop {
    var changed: (Calm) -> Void = { _ in }, resized: () -> Void = {}
    private weak var window: NSWindow?
    private var timer: Timer?, ears: [(NotificationCenter, Any)] = [], locked = false, dark = false, free = CGRect.zero, beats = 0, unplugged = false
    private(set) var calm = Calm.full

    func follow(_ w: NSWindow?, on: Bool) {
        guard on, let w else { return stop() }
        window = w; free = w.screen?.visibleFrame ?? .zero
        if timer == nil {
            func hear(_ c: NotificationCenter, _ n: Notification.Name, _ f: @escaping () -> Void = {}) { ears.append((c, c.addObserver(forName: n, object: nil, queue: .main) { [weak self] _ in f(); self?.look() })) }
            let all = DistributedNotificationCenter.default(), ws = NSWorkspace.shared.notificationCenter
            hear(all, .init("com.apple.screenIsLocked")) { [weak self] in self?.locked = true }; hear(all, .init("com.apple.screenIsUnlocked")) { [weak self] in self?.locked = false }
            hear(ws, NSWorkspace.screensDidSleepNotification) { [weak self] in self?.dark = true }; hear(ws, NSWorkspace.screensDidWakeNotification) { [weak self] in self?.dark = false }
            for n in [NSWorkspace.didWakeNotification, NSWorkspace.activeSpaceDidChangeNotification, NSWorkspace.didActivateApplicationNotification, NSWorkspace.didHideApplicationNotification] { hear(ws, n) }
            hear(.default, .NSProcessInfoPowerStateDidChange)
            let t = Timer(timeInterval: 1, repeats: true) { [weak self] _ in self?.look() }
            t.tolerance = 0.3; RunLoop.main.add(t, forMode: .common); timer = t; beats = 0
        }
        look()
    }
    private func stop() {
        timer?.invalidate(); timer = nil; ears.forEach { $0.0.removeObserver($0.1) }; ears = []; window = nil; locked = false; dark = false
        if calm != .full { calm = .full; changed(.full) }
    }

    func look() {
        guard timer != nil, let window, let s = window.screen else { return }
        if s.visibleFrame != free { free = s.visibleFrame; resized() } // the Dock changed side, size or display
        if beats % 15 == 0 { unplugged = Self.onBattery() }; beats += 1
        let hidden = locked || dark || !window.isVisible || !window.occlusionState.contains(.visible) || covered(s)
        let to: Calm = hidden ? .still : ProcessInfo.processInfo.isLowPowerModeEnabled ? .low : unplugged ? .battery : .full
        if to != calm { calm = to; changed(to) }
    }
    static func onBattery() -> Bool {
        guard let i = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let t = IOPSGetProvidingPowerSourceType(i)?.takeUnretainedValue() else { return false }
        return t as String == kIOPMBatteryPowerKey
    }
    /// Do the windows together cover everything between the menu bar and the Dock? macOS only tells when not a single point is left,
    /// and with a maximized window the menu bar's transparent strip is still left.
    private func covered(_ s: NSScreen) -> Bool {
        guard let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [Info], let first = NSScreen.screens.first else { return false }
        let v = s.visibleFrame, r = CGRect(x: v.minX, y: first.frame.maxY - v.maxY, width: v.width, height: v.height) // origin at the top
        return blanketed(r, by: all.compactMap { w in
            guard w["kCGWindowLayer"] as? Int == 0, (w["kCGWindowAlpha"] as? Double ?? 1) > 0.99, let d = w["kCGWindowBounds"] else { return nil }
            return CGRect(dictionaryRepresentation: d as! CFDictionary)
        })
    }
}

/// A grid of points is enough: a gap of a few pixels doesn't show the room.
func blanketed(_ r: CGRect, by all: [CGRect]) -> Bool {
    let near = all.filter { $0.intersects(r) }; guard !near.isEmpty, r.width > 0, r.height > 0 else { return false }
    for i in 0..<24 { for j in 0..<16 {
        let p = CGPoint(x: r.minX + r.width * (CGFloat(i) + 0.5) / 24, y: r.minY + r.height * (CGFloat(j) + 0.5) / 16)
        if !near.contains(where: { $0.contains(p) }) { return false }
    } }
    return true
}

extension Camera {
    /// What has to appear whole: record, cover and lyrics.
    var keep: CGRect {
        let l = at(-1, 0).x, r = at(1, 0).x, t = at(0, -1).y, b = at(0, 1).y, s = sleeve.reduce(CGRect.null) { $0.union(CGRect(origin: $1, size: .zero)) }
        return CGRect(x: l, y: t, width: r - l, height: b - t).union(s).union(wall.isEmpty ? .null : wall)
    }
    /// Slides the photo, leaving no empty edge, until what matters comes out from under the Dock and the menu bar.
    func dodge(_ o: CGPoint, _ k: CGFloat, _ size: CGSize, _ i: NSEdgeInsets) -> CGPoint {
        func slide(_ o: CGFloat, _ lo: CGFloat, _ hi: CGFloat, _ a: CGFloat, _ z: CGFloat, _ slack: CGFloat) -> CGFloat {
            let to = hi - lo > z - a ? (a + z - lo - hi) / 2 : min(max(o, a - lo), z - hi)
            return min(0, max(slack, to))
        }
        let b = keep, m: CGFloat = 12
        return CGPoint(x: slide(o.x, b.minX * k, b.maxX * k, i.left + m, size.width - i.right - m, size.width - W * k), y: slide(o.y, b.minY * k, b.maxY * k, i.top + m, size.height - i.bottom - m, size.height - H * k))
    }
}

extension App {
    /// What the menu bar and the Dock cover of the room.
    func shade(_ s: NSScreen) -> NSEdgeInsets {
        let f = s.frame, v = s.visibleFrame
        return NSEdgeInsets(top: f.maxY - v.maxY, left: v.minX - f.minX, bottom: v.minY - f.minY, right: f.maxX - v.maxX)
    }
    func watchDesk() {
        desk.changed = { [weak self] c in
            guard let self else { return }
            view.calm = c; player.relaxed = c == .still && !prefs.bool(forKey: "crackle")
        }
        desk.resized = { [weak self] in self?.configure() }
    }
    /// Enters and leaves wallpaper mode. On leaving, returns to the previous mode.
    @objc func toggleWall() { mode == "fundo" ? leaveWall() : enterWall() }
    func enterWall() {
        guard mode != "fundo" else { return }
        transition { self.prefs.set(self.mode, forKey: "antesDoFundo"); self.prefs.set("fundo", forKey: "mode") }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { if self.mode == "fundo" { self.view.whisper(tr("Pra sair, clique no Discko no Dock ou na barra de menus")) } }
    }
    func leaveWall() { transition { self.prefs.set(self.prefs.string(forKey: "antesDoFundo") == "cheia" ? "cheia" : "janela", forKey: "mode") }; NSApp.activate(ignoringOtherApps: true) }
}
