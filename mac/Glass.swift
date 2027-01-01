import AppKit

// MARK: - Glass pieces, used in the welcome screen and in the settings

/// Liquid Glass on macOS 26 or newer; before that, the usual frosted glass.
func pane(_ radius: CGFloat, tint: NSColor? = nil, clear: Bool = false) -> NSView {
    if #available(macOS 26, *) {
        let g = NSGlassEffectView(); g.cornerRadius = radius; g.tintColor = tint; g.style = clear ? .clear : .regular; return g
    }
    let v = NSVisualEffectView(); v.material = .hudWindow; v.blendingMode = .withinWindow; v.state = .active; v.wantsLayer = true
    v.layer?.cornerRadius = radius; v.layer?.masksToBounds = true; v.layer?.borderWidth = 0.5; v.layer?.borderColor = rgba(255, 255, 255, 0.26)
    if let tint { let t = NSView(); t.wantsLayer = true; t.layer?.backgroundColor = tint.cgColor; t.autoresizingMask = [.width, .height]; v.addSubview(t) }
    return v
}
func words(_ t: String, _ size: CGFloat, _ w: NSFont.Weight = .regular, _ a: CGFloat = 1, wrap: CGFloat? = nil) -> NSTextField {
    let l = wrap == nil ? NSTextField(labelWithString: t) : NSTextField(wrappingLabelWithString: t)
    l.font = .systemFont(ofSize: size, weight: w); l.textColor = NSColor(white: 1, alpha: a); l.isSelectable = false
    if let wrap { l.preferredMaxLayoutWidth = wrap; l.frame.size = l.sizeThatFits(NSSize(width: wrap, height: 2000)); l.frame.size.width = wrap } else { l.sizeToFit() }
    return l
}
func spring(_ l: CALayer, _ key: String, _ from: Any?, _ to: Any?, stiff: CGFloat = 170, damp: CGFloat = 22, delay: Double = 0) {
    let a = CASpringAnimation(keyPath: key); a.fromValue = from; a.toValue = to; a.stiffness = stiff; a.damping = damp; a.duration = a.settlingDuration; a.fillMode = .backwards
    if delay > 0 { a.beginTime = CACurrentMediaTime() + delay }
    l.add(a, forKey: key)
}

/// Clickable piece that isn't an NSButton: gets the pointing hand.
protocol Tappable { var tappable: Bool { get } }
extension Slider: Tappable { var tappable: Bool { true } }
extension Toggle: Tappable { var tappable: Bool { true } }
extension GlassButton: Tappable { var tappable: Bool { on } }
extension Record: Tappable { var tappable: Bool { on } }

/// Glass button: grows a touch under the mouse and sinks on click.
final class GlassButton: NSView {
    private let act: () -> Void, name: NSTextField, back: NSView, light = Still()
    private var inside = false, down = false
    var on = true { didSet { alphaValue = on ? 1 : 0.45 } }
    init(_ t: String, icon: String? = nil, main: Bool = false, size: CGFloat = 15, act: @escaping () -> Void) {
        self.act = act; let t = tr(t); name = words(t, size, .semibold, main ? 1 : 0.92); let h = (size * 2.75).rounded()
        let pic = icon.flatMap { NSImage(systemSymbolName: $0, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: size - 1, weight: .semibold)) }.map { NSImageView(image: $0) }
        pic?.contentTintColor = name.textColor; pic?.sizeToFit(); let lead = pic.map { ceil($0.frame.width) + 6 } ?? 0
        back = pane(h / 2, tint: main ? NSColor(srgbRed: 0.86, green: 0.5, blue: 0.2, alpha: 0.75) : nil)
        super.init(frame: CGRect(x: 0, y: 0, width: ceil(name.frame.width) + lead + h * 1.05, height: h))
        wantsLayer = true; layer?.masksToBounds = false
        light.cornerRadius = h / 2; light.backgroundColor = rgba(255, 255, 255); light.opacity = 0
        addSubview(back); let glow = NSView(); glow.wantsLayer = true; glow.frame = bounds; if main { glow.layer?.backgroundColor = rgba(222, 128, 48, 0.62); glow.layer?.cornerRadius = h / 2 }; glow.layer?.addSublayer(light); addSubview(glow); addSubview(name)
        back.frame = bounds; light.frame = bounds; name.frame.origin = CGPoint(x: (bounds.width - name.frame.width + lead) / 2, y: (h - name.frame.height) / 2)
        if let pic { addSubview(pic); pic.frame.origin = CGPoint(x: name.frame.minX - lead, y: (h - pic.frame.height) / 2) }
        setAccessibilityElement(true); setAccessibilityRole(.button); setAccessibilityLabel(t)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))
    }
    required init?(coder: NSCoder) { nil }
    var title: String { get { name.stringValue } set { name.stringValue = newValue; name.sizeToFit(); name.frame.origin.x = (bounds.width - name.frame.width) / 2 } }
    private func show() {
        guard let l = layer else { return }
        let s: CGFloat = down ? 0.96 : inside ? 1.04 : 1, c = CGPoint(x: bounds.midX - l.anchorPoint.x * bounds.width, y: bounds.midY - l.anchorPoint.y * bounds.height)
        var t = CATransform3DMakeTranslation(c.x, c.y, 0); t = CATransform3DScale(t, s, s, 1); t = CATransform3DTranslate(t, -c.x, -c.y, 0)
        spring(l, "transform", NSValue(caTransform3D: l.presentation()?.transform ?? l.transform), NSValue(caTransform3D: t), stiff: 320, damp: 20); l.transform = t
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = light.presentation()?.opacity ?? 0; a.duration = 0.18; light.opacity = down ? 0.16 : inside ? 0.09 : 0; light.add(a, forKey: "o")
    }
    override func hitTest(_ p: NSPoint) -> NSView? { on && !isHidden && frame.contains(p) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseEntered(with e: NSEvent) { inside = true; show() }
    override func mouseExited(with e: NSEvent) { inside = false; show() }
    override func mouseDown(with e: NSEvent) { down = true; show() }
    override func mouseUp(with e: NSEvent) { down = false; show(); if bounds.contains(convert(e.locationInWindow, from: nil)) { act() } }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
    override func accessibilityPerformPress() -> Bool { guard on else { return false }; act(); return true }
}

/// On/off switch.
final class Toggle: NSView {
    private let rail = Still(), knob = Still(), act: (Bool) -> Void
    private(set) var on: Bool
    init(_ label: String, _ on: Bool, _ act: @escaping (Bool) -> Void) {
        self.on = on; self.act = act; super.init(frame: CGRect(x: 0, y: 0, width: 46, height: 26)); wantsLayer = true
        rail.frame = bounds; rail.cornerRadius = 13; knob.cornerRadius = 10.5; knob.backgroundColor = rgba(255, 252, 247); knob.shadowOpacity = 0.35; knob.shadowRadius = 3; knob.shadowOffset = .zero
        layer?.addSublayer(rail); layer?.addSublayer(knob); show(false)
        setAccessibilityElement(true); setAccessibilityRole(.checkBox); setAccessibilityLabel(tr(label))
    }
    required init?(coder: NSCoder) { nil }
    private func show(_ animated: Bool) {
        let to = CGRect(x: on ? 22.5 : 2.5, y: 2.5, width: 21, height: 21), color = on ? Bar.amber.cgColor : rgba(255, 255, 255, 0.2)
        if animated {
            spring(knob, "position.x", knob.presentation()?.position.x ?? knob.position.x, to.midX, stiff: 380, damp: 28)
            let a = CABasicAnimation(keyPath: "backgroundColor"); a.fromValue = rail.presentation()?.backgroundColor; a.duration = 0.2; rail.add(a, forKey: "c")
        }
        knob.frame = to; rail.backgroundColor = color
    }
    /// Sets the position without telling anyone.
    func set(_ v: Bool) { if v != on { on = v; show(true) } }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
    func flip() { on.toggle(); show(true); act(on) }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with e: NSEvent) {}
    override func mouseUp(with e: NSEvent) { if bounds.insetBy(dx: -8, dy: -8).contains(convert(e.locationInWindow, from: nil)) { flip() } }
    override func accessibilityValue() -> Any? { on ? 1 : 0 }
    override func accessibilityPerformPress() -> Bool { flip(); return true }
}
