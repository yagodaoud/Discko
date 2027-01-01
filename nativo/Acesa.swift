import AppKit
import IOKit.ps
import IOKit.pwr_mgt

// MARK: - Tela acesa: em tela cheia e com música, o Mac não apaga a tela, como num player de filme

/// Segura a tela enquanto `wanted` disser que sim. Bloqueou o Mac ou saiu da tomada, solta.
final class Awake {
    /// Sala em tela cheia, à mostra e tocando.
    var wanted: () -> Bool = { false }
    private var id = IOPMAssertionID(0), held = false, locked = false, plug: CFRunLoopSource?

    func start() {
        let all = DistributedNotificationCenter.default()
        for (n, on) in [("com.apple.screenIsLocked", true), ("com.apple.screenIsUnlocked", false)] {
            all.addObserver(forName: .init(n), object: nil, queue: .main) { [weak self] _ in self?.locked = on; self?.look() }
        }
        // avisa só quando troca entre tomada e bateria
        plug = IOPSCreateLimitedPowerNotification({ Unmanaged<Awake>.fromOpaque($0!).takeUnretainedValue().look() }, Unmanaged.passUnretained(self).toOpaque())?.takeRetainedValue()
        if let plug { CFRunLoopAddSource(CFRunLoopGetMain(), plug, .commonModes) }
        look()
    }

    func look() {
        let on = wanted() && !locked && !Backdrop.onBattery()
        guard on != held else { return }
        if on { held = IOPMAssertionCreateWithName(kIOPMAssertPreventUserIdleDisplaySleep as CFString, IOPMAssertionLevel(kIOPMAssertionLevelOn), "Discko: music playing in full screen" as CFString, &id) == kIOReturnSuccess }
        else { IOPMAssertionRelease(id); held = false }
    }
}
