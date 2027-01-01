import AppKit
import CryptoKit

// MARK: - New version: looks on GitHub and, when the person clicks, downloads, checks and swaps the app

final class Updater: NSObject, URLSessionDownloadDelegate {
    enum Step: Equatable { case none, ready, loading(Int), closing, failed }
    private(set) var step = Step.none { didSet { if step != oldValue { changed?() } } }
    var changed: (() -> Void)?, leaving: (() -> Void)?

    private struct Found { let version: String, url: URL, sha: String }
    private struct Trouble: Error {}
    private static let latest = URL(string: "https://api.github.com/repos/yagodaoud/Discko/releases/latest")!, page = URL(string: "https://github.com/yagodaoud/Discko/releases/latest")!
    private let mine = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0"
    private var found: Found?, down: URLSession?

    /// Once a day; without internet, tries again in an hour.
    func watch(after d: Double = 8) {
        DispatchQueue.main.asyncAfter(deadline: .now() + d) { [weak self] in self?.look() }
    }
    private func look() {
        var q = URLRequest(url: Self.latest, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 20); q.setValue("Discko", forHTTPHeaderField: "User-Agent")
        URLSession.shared.dataTask(with: q) { [weak self] d, _, _ in
            let info = d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? Info }
            DispatchQueue.main.async {
                guard let self else { return }
                guard let tag = info?["tag_name"] as? String else { return self.watch(after: 3600) }
                let v = tag.hasPrefix("v") ? String(tag.dropFirst()) : tag
                guard v.compare(self.mine, options: .numeric) == .orderedDescending,
                      let a = (info?["assets"] as? [Info])?.first(where: { $0["name"] as? String == "Discko.dmg" }),
                      let u = (a["browser_download_url"] as? String).flatMap(URL.init(string:)), u.scheme == "https", u.host == "github.com",
                      let sha = a["digest"] as? String, sha.hasPrefix("sha256:") else { return self.watch(after: 86400) }
                self.found = Found(version: v, url: u, sha: String(sha.dropFirst(7))); self.step = .ready
            }
        }.resume()
    }

    /// The click on the button.
    func go() {
        guard step == .ready || step == .failed, let found else { return }
        // opened from inside the .dmg, from a macOS temporary copy or from a folder without permission: it can't be swapped
        let app = Bundle.main.bundleURL, path = app.path
        if step == .failed || path.contains("/AppTranslocation/") || path.hasPrefix("/Volumes/") || !FileManager.default.isWritableFile(atPath: app.deletingLastPathComponent().path) { NSWorkspace.shared.open(Self.page); return }
        step = .loading(0)
        let s = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: .main); down = s; s.downloadTask(with: found.url).resume()
    }
    func urlSession(_ s: URLSession, downloadTask: URLSessionDownloadTask, didWriteData: Int64, totalBytesWritten n: Int64, totalBytesExpectedToWrite all: Int64) {
        if all > 0 { step = .loading(min(100, Int(n * 100 / all))) }
    }
    func urlSession(_ s: URLSession, task: URLSessionTask, didCompleteWithError e: Error?) { s.finishTasksAndInvalidate(); if e != nil { step = .failed } }
    func urlSession(_ s: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo file: URL) {
        let fm = FileManager.default, dir = fm.temporaryDirectory.appendingPathComponent("discko-\(UUID().uuidString)"), dmg = dir.appendingPathComponent("Discko.dmg")
        // the file goes away when this function ends
        guard let found, (try? fm.createDirectory(at: dir, withIntermediateDirectories: true)) != nil, (try? fm.moveItem(at: file, to: dmg)) != nil else { step = .failed; return }
        step = .closing
        DispatchQueue.global(qos: .userInitiated).async {
            let ok = (try? Self.swap(dmg, in: dir, for: found)) != nil
            try? fm.removeItem(at: dir)
            DispatchQueue.main.async { if ok { self.leaving?(); Self.reopen() } else { self.step = .failed } }
        }
    }

    private static func swap(_ dmg: URL, in dir: URL, for new: Found) throws {
        let fm = FileManager.default, app = Bundle.main.bundleURL, disk = dir.appendingPathComponent("disco"), inside = disk.appendingPathComponent("Discko.app")
        guard SHA256.hash(data: try Data(contentsOf: dmg)).map({ String(format: "%02x", $0) }).joined() == new.sha else { throw Trouble() }
        try fm.createDirectory(at: disk, withIntermediateDirectories: true)
        try run("/usr/bin/hdiutil", "attach", "-quiet", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", disk.path, dmg.path)
        defer { try? run("/usr/bin/hdiutil", "detach", "-quiet", "-force", disk.path) }
        try run("/usr/bin/codesign", "--verify", "--deep", "--strict", inside.path)
        let info = NSDictionary(contentsOf: inside.appendingPathComponent("Contents/Info.plist"))
        guard info?["CFBundleIdentifier"] as? String == Bundle.main.bundleIdentifier, info?["CFBundleShortVersionString"] as? String == new.version else { throw Trouble() }
        // copies to the app's own disk and only then swaps, at once
        let near = try fm.url(for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: app, create: true); defer { try? fm.removeItem(at: near) }
        let copy = near.appendingPathComponent("Discko.app"); try fm.copyItem(at: inside, to: copy)
        _ = try fm.replaceItemAt(app, withItemAt: copy, options: .usingNewMetadataOnly)
    }
    private static func run(_ tool: String, _ args: String...) throws {
        let p = Process(); p.executableURL = URL(fileURLWithPath: tool); p.arguments = args; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice
        try p.run(); p.waitUntilExit(); if p.terminationStatus != 0 { throw Trouble() }
    }
    /// Waits for this process to quit and opens the new one.
    private static func reopen() {
        let p = Process(); p.executableURL = URL(fileURLWithPath: "/bin/sh")
        p.arguments = ["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open \"$2\"", "sh", "\(getpid())", Bundle.main.bundleURL.path]
        try? p.run(); NSApp.terminate(nil)
    }
}
