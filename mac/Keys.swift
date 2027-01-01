import Foundation
import Security

// MARK: - The Spotify authorization in the macOS Keychain

/// Without a paid certificate, each Discko version is another program to the Keychain: the new one has to ask to read what the old one stored,
/// and can't even delete it. So the key is always rewritten on behalf of the open version. Use off the main thread.
enum Vault {
    static var name = "Discko"
    /// Only exists between one version closing to update and the new one opening; only the user can read it.
    static var bridge = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Discko/passagem")
    private static var slot: [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: name, kSecAttrAccount: "spotify"] }

    static func store(_ t: String?) {
        if ![errSecSuccess, errSecItemNotFound].contains(silently({ SecItemDelete(slot as CFDictionary) })) { // belongs to another version: the macOS tool can delete it
            let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/bin/security"); p.arguments = ["delete-generic-password", "-s", name, "-a", "spotify"]
            p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice; if (try? p.run()) != nil { p.waitUntilExit() }
        }
        if let t { SecItemAdd(slot.merging([kSecValueData: Data(t.utf8), kSecAttrLabel: "\(name) (Spotify)"]) { $1 } as CFDictionary, nil) }
    }
    static func stored(ask: Bool = true) -> String? {
        if let d = try? Data(contentsOf: bridge), !d.isEmpty { let t = String(decoding: d, as: UTF8.self); store(t); try? FileManager.default.removeItem(at: bridge); return t }
        if let t = silently(read) { return t }
        guard ask, let t = read() else { return nil } // here macOS asks, just once
        store(t); return t
    }
    /// Before opening the new version.
    static func handOver() {
        guard let t = stored(ask: false) else { return }
        try? FileManager.default.createDirectory(at: bridge.deletingLastPathComponent(), withIntermediateDirectories: true); try? FileManager.default.removeItem(at: bridge)
        if FileManager.default.createFile(atPath: bridge.path, contents: Data(t.utf8), attributes: [.posixPermissions: 0o600]) { store(nil) }
    }
    private static func read() -> String? {
        var r: CFTypeRef?
        return SecItemCopyMatching(slot.merging([kSecReturnData: true]) { $1 } as CFDictionary, &r) == errSecSuccess ? (r as? Data).map { String(decoding: $0, as: UTF8.self) } : nil
    }
    /// Instead of opening the password window, just fails.
    private static func silently<T>(_ f: () -> T) -> T { SecKeychainSetUserInteractionAllowed(false); defer { SecKeychainSetUserInteractionAllowed(true) }; return f() }
}
