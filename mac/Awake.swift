import AppKit
import IOKit.ps
import IOKit.pwr_mgt

// MARK: - Awake screen: in full screen with music playing, the Mac keeps the display on, like a movie player

/// Holds the display for as long as `wanted` says so. Lets go when the Mac is locked or unplugged.
final class Awake {
    /// Room in full screen, visible and playing.
    var wanted: () -> Bool = { false }
    private var id = IOPMAssertionID(0), held = false, locked = false, plug: CFRunLoopSource?

    func start() {
        let all = DistributedNotificationCenter.default()
        for (n, on) in [("com.apple.screenIsLocked", true), ("com.apple.screenIsUnlocked", false)] {
            all.addObserver(forName: .init(n), object: nil, queue: .main) { [weak self] _ in self?.locked = on; self?.look() }
        }
        // only fires when switching between power adapter and battery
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
