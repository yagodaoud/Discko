import AppKit
import Carbon
import CryptoKit

// MARK: - YouTube Music pelo Now Playing do macOS (via /usr/bin/perl + NowPlaying.dylib)

/// Um cliente informado pelo MediaRemote.
struct MediaClient: Equatable {
    let bundle, name: String, pid: Int
    let playing: Bool
    let title, artist, album: String
    let duration, elapsed, timestamp, rate: Double
    let mediaType: String
    let artFile: String, artW, artH: Int
    let commands: Set<Int>

    static func decode(_ json: Data) -> [MediaClient] {
        guard let root = (try? JSONSerialization.jsonObject(with: json)) as? Info,
              let rows = root["clients"] as? [Info] else { return [] }
        return rows.map { r in
            MediaClient(
                bundle: r["bundle"] as? String ?? "", name: r["name"] as? String ?? "", pid: r["pid"] as? Int ?? 0,
                playing: r["playing"] as? Bool ?? false,
                title: (r["title"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines),
                artist: (r["artist"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines),
                album: (r["album"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines),
                duration: r["duration"] as? Double ?? 0, elapsed: r["elapsed"] as? Double ?? 0,
                timestamp: r["timestamp"] as? Double ?? 0, rate: r["rate"] as? Double ?? 0,
                mediaType: r["mediaType"] as? String ?? "",
                artFile: r["artFile"] as? String ?? "", artW: r["artW"] as? Int ?? 0, artH: r["artH"] as? Int ?? 0,
                commands: Set(r["commands"] as? [Int] ?? [])
            )
        }
    }
}

/// Processo persistente do /usr/bin/perl que conversa com o MediaRemote sem custo de abrir a cada segundo.
private final class MediaBridge {
    private let q = DispatchQueue(label: "discko.mediaremote")
    private var proc: Process?, input: FileHandle?, output: FileHandle?, buf = Data(), alive = false
    private let dylib: String?, artDir: String

    init(artDir: String) {
        self.artDir = artDir
        self.dylib = Bundle.main.url(forResource: "NowPlaying", withExtension: "dylib")?.path
    }
    func stop() {
        q.async { [weak self] in self?.close() }
    }
    func ask(_ line: String, _ done: @escaping (Data?) -> Void) {
        q.async { [weak self] in
            guard let self else { DispatchQueue.main.async { done(nil) }; return }
            let d = self.send(line)
            DispatchQueue.main.async { done(d) }
        }
    }
    private func start() -> Bool {
        if alive, proc?.isRunning == true { return true }
        close()
        guard let dylib, FileManager.default.fileExists(atPath: dylib) else { return false }
        let p = Process(), inp = Pipe(), out = Pipe()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/perl")
        p.arguments = ["-MDynaLoader", "-e", "my $l=DynaLoader::dl_load_file($ARGV[0],0) or die; my $s=DynaLoader::dl_find_symbol($l,'np_serve') or die; DynaLoader::dl_install_xsub('main::np_serve',$s); np_serve();", dylib]
        var env = ProcessInfo.processInfo.environment
        env["DISCKO_ART_DIR"] = artDir
        p.environment = env
        p.standardInput = inp; p.standardOutput = out; p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { return false }
        proc = p; input = inp.fileHandleForWriting; output = out.fileHandleForReading; buf = Data(); alive = true
        return true
    }
    private func send(_ line: String) -> Data? {
        guard start(), let input, let output else { return nil }
        do { try input.write(contentsOf: Data((line + "\n").utf8)) } catch { close(); return nil }
        let fd = output.fileDescriptor
        while true {
            if let nl = buf.firstIndex(of: 0x0A) {
                let row = buf[..<nl]; buf.removeSubrange(...nl); return Data(row)
            }
            var pfd = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
            let r = poll(&pfd, 1, 2000)
            if r <= 0 { close(); return nil }
            var tmp = [UInt8](repeating: 0, count: 8192)
            let n = Darwin.read(fd, &tmp, tmp.count)
            if n <= 0 { close(); return nil }
            buf.append(contentsOf: tmp[..<n])
        }
    }
    private func close() {
        alive = false
        if let input { try? input.write(contentsOf: Data("quit\n".utf8)); try? input.close() }
        try? output?.close()
        if let p = proc, p.isRunning { p.terminate() }
        proc = nil; input = nil; output = nil; buf = Data()
    }
}

/// YouTube Music em app web (Chrome/Edge/Brave/Safari), app desktop (Pear/th-ch) ou aba de navegador (Zen, Firefox, Chrome, Safari, Edge, Brave, Arc...).
final class YouTubeMusic: Source {
    /// Apps dedicados ao YouTube Music, conhecidos pelo identificador.
    static let dedicatedIDs = ["com.github.th-ch.youtube-music", "com.github.pear-devs.pear-desktop", "app.ytmdesktop.ytmdesktop", "com.ytmdesktop.ytmdesktop"]
    /// Navegadores onde o YouTube Music pode estar aberto numa aba comum.
    static let browserPrefixes = [
        "app.zen-browser.", "org.mozilla.firefox", "org.mozilla.nightly", "io.gitlab.librewolf", "one.ablaze.floorp",
        "com.google.chrome", "org.chromium.chromium", "com.microsoft.edgemac", "com.brave.browser",
        "company.thebrowser.browser", "com.apple.safari", "com.vivaldi.vivaldi", "com.operasoftware.opera", "com.kagi.kagimacos",
    ]
    /// Navegadores Chromium e Safari onde dá para conferir URLs das abas via Automação (sem JS e só se já autorizado).
    private static let chromiumIDs = Set(["com.google.chrome", "com.google.chrome.canary", "com.google.chrome.beta", "org.chromium.chromium", "com.microsoft.edgemac", "com.brave.browser", "company.thebrowser.browser", "com.vivaldi.vivaldi", "com.operasoftware.opera"])

    private static let shelf: URL = {
        let u = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Discko/capas")
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true); return u
    }()
    private let bridge = MediaBridge(artDir: YouTubeMusic.shelf.path)
    private let osascript = URL(fileURLWithPath: "/usr/bin/osascript")
    private var current: MediaClient?
    private var arts: [String: String] = [:], asking = Set<String>()
    private var scannedAt = Date.distantPast, discoveredApps: [(bundle: String, url: URL)] = []

    var bundleID: String { current?.bundle ?? installedApp?.bundle ?? "" }
    /// App web (PWA) ou app desktop do YouTube Music instalado neste Mac, se houver.
    var installedApp: (bundle: String, url: URL)? {
        refreshDiscovery()
        return discoveredApps.first
    }
    var installed: URL? { installedApp?.url }
    var app: NSRunningApplication? {
        if let c = current, let r = NSRunningApplication(processIdentifier: pid_t(c.pid)), !r.isTerminated { return r }
        let running = NSWorkspace.shared.runningApplications.filter { !$0.isTerminated }
        let extras = discoveredBundles
        if let d = running.first(where: { $0.bundleIdentifier.map { Self.isDedicated($0, extraBundles: extras) } == true }) { return d }
        return nil
    }
    /// Algum navegador ou app do YouTube Music aberto agora: fora disso, nem acorda o /usr/bin/perl.
    var anyCandidateRunning: Bool {
        let extras = discoveredBundles
        return NSWorkspace.shared.runningApplications.contains { app in
            guard !app.isTerminated, let id = app.bundleIdentifier else { return false }
            return Self.isDedicated(id, extraBundles: extras) || Self.isBrowser(id)
        }
    }
    private var discoveredBundles: Set<String> { refreshDiscovery(); return Set(discoveredApps.map(\.bundle)) }

    func stop() { bridge.stop() }

    func open() {
        if let r = app { r.activate(); return }
        if let u = installedApp?.url { NSWorkspace.shared.openApplication(at: u, configuration: .init()); return }
        if let u = URL(string: "https://music.youtube.com") { NSWorkspace.shared.open(u) }
    }

    func read(_ done: @escaping (Info) -> Void) {
        guard anyCandidateRunning else { current = nil; return done(["status": "idle"]) }
        let extras = discoveredBundles
        bridge.ask("read") { [weak self] data in
            guard let self, let data else { return done(["status": "idle"]) }
            let clients = MediaClient.decode(data)
            // conferência silenciosa de abas roda fora da thread principal (e só se Automação já foi liberada antes)
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                guard let self else { return }
                let chosen = Self.pick(clients, extraBundles: extras) { self.silentTabCheck($0) }
                DispatchQueue.main.async {
                    guard let chosen else { self.current = nil; return done(["status": "idle"]) }
                    self.current = chosen
                    let art = self.resolveArt(chosen)
                    done(Self.info(from: chosen, art: art))
                }
            }
        }
    }

    func send(_ c: Command, done: @escaping () -> Void) {
        switch c {
        case .search(let q, _):
            var comp = URLComponents(string: "https://music.youtube.com/search")!
            comp.queryItems = [.init(name: "q", value: q)]
            if let u = comp.url { NSWorkspace.shared.open(u) }
            return done()
        case .volume, .shuffle, .repeating, .like, .play, .playIn, .transfer:
            return done()
        default: break
        }
        guard let cur = current else {
            if case .playpause = c { open() }
            return done()
        }
        let line: String
        switch c {
        case .playpause: line = "cmd \(cur.pid) \(cur.bundle) 2"
        case .next: line = "cmd \(cur.pid) \(cur.bundle) 4"
        case .previous: line = "cmd \(cur.pid) \(cur.bundle) 5"
        case .seek(let ms): line = String(format: "cmd %d %@ 24 %.3f", cur.pid, cur.bundle, Double(max(0, ms)) / 1000.0)
        default: return done()
        }
        bridge.ask(line) { _ in done() }
    }

    // MARK: Descoberta de apps web (Chrome/Edge/Brave/Safari) e desktop

    private func refreshDiscovery() {
        guard -scannedAt.timeIntervalSinceNow > 30 else { return }
        scannedAt = Date()
        var found: [(String, URL)] = []
        let fm = FileManager.default, home = fm.homeDirectoryForCurrentUser
        let dirs = [
            home.appendingPathComponent("Applications/Chrome Apps.localized"),
            home.appendingPathComponent("Applications/Edge Apps.localized"),
            home.appendingPathComponent("Applications/Brave Browser Apps.localized"),
            home.appendingPathComponent("Applications"),
            URL(fileURLWithPath: "/Applications"),
        ]
        var seen = Set<String>()
        for id in Self.dedicatedIDs {
            if let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id), seen.insert(id.lowercased()).inserted {
                found.append((id, u))
            }
        }
        for dir in dirs {
            guard let items = try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil) else { continue }
            for u in items where u.pathExtension == "app" {
                let plist = u.appendingPathComponent("Contents/Info.plist")
                guard let d = NSDictionary(contentsOf: plist), let id = d["CFBundleIdentifier"] as? String else { continue }
                let low = id.lowercased()
                let crURL = (d["CrAppModeShortcutURL"] as? String ?? "").lowercased()
                let safariURL = ((d["Manifest"] as? [String: Any])?["start_url"] as? String ?? "").lowercased()
                if Self.isDedicated(id) || crURL.contains("music.youtube.com") || safariURL.contains("music.youtube.com") {
                    if seen.insert(low).inserted { found.append((id, u)) }
                }
            }
        }
        discoveredApps = found
    }

    // MARK: Classificação pura (testável com amostras gravadas)

    static func isDedicated(_ bundle: String, extraBundles: Set<String> = []) -> Bool {
        let low = bundle.lowercased()
        if low.isEmpty { return false }
        if extraBundles.contains(where: { $0.lowercased() == low }) { return true }
        if low.contains("cinhimbnkkaeohfg") || low.contains("youtube-music") || low.contains("ytmdesktop") { return true }
        return dedicatedIDs.contains(low)
    }

    static func isBrowser(_ bundle: String) -> Bool {
        let low = bundle.lowercased()
        if low.isEmpty || low.contains(".webapp.") || low.contains(".app.") { return false }
        return browserPrefixes.contains { low == $0 || low.hasPrefix($0) }
    }

    /// 1:1 com folga de 15%: capas de música são quadradas; miniaturas do YouTube (16:9 ou 4:3) não.
    static func isSquare(_ w: Int, _ h: Int) -> Bool {
        guard w > 0, h > 0 else { return true }
        return min(w, h) * 100 >= max(w, h) * 85
    }

    /// "Radiohead - Topic" → "Radiohead" (ajuda tanto na capa quanto na busca de letras).
    static func cleanArtist(_ s: String) -> String {
        let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.lowercased().hasSuffix(" - topic") { return String(t.dropLast(8)).trimmingCharacters(in: .whitespaces) }
        return t
    }

    /// Decide se o cliente do MediaRemote é música do YouTube Music e não um vídeo comum do YouTube ou outra aba.
    static func accept(_ c: MediaClient, extraBundles: Set<String> = [], tabURLMatch: Bool? = nil) -> Bool {
        guard !c.title.isEmpty else { return false }
        if isDedicated(c.bundle, extraBundles: extraBundles) { return true }
        guard isBrowser(c.bundle) else { return false }
        if let tab = tabURLMatch { return tab }
        guard !c.artist.isEmpty else { return false }
        if c.mediaType.lowercased().contains("video") { return false }
        // Sem ler abas (Gecko/Zen/Firefox ou sem Automação):
        // capa 1:1 quadrada (YouTube Music envia 512x512 / 544x544; vídeos comuns do YouTube enviam 16:9 ou 4:3)
        // ou álbum preenchido quando a capa ainda não chegou.
        if c.artW > 0, c.artH > 0 { return isSquare(c.artW, c.artH) }
        return !c.album.isEmpty
    }

    static func pick(_ clients: [MediaClient], extraBundles: Set<String> = [], tabCheck: (MediaClient) -> Bool? = { _ in nil }) -> MediaClient? {
        let valid = clients.filter { accept($0, extraBundles: extraBundles, tabURLMatch: tabCheck($0)) }
        func score(_ c: MediaClient) -> Int {
            (c.playing ? 4 : 0) + (isDedicated(c.bundle, extraBundles: extraBundles) ? 2 : 1)
        }
        return valid.max { score($0) < score($1) }
    }

    static func info(from c: MediaClient, now: Double = Date().timeIntervalSince1970, art: String) -> Info {
        let durMs = max(0, Int((c.duration * 1000).rounded()))
        let rawSec = c.playing && c.rate > 0 && c.timestamp > 0 ? c.elapsed + max(0, now - c.timestamp) * c.rate : c.elapsed
        let rawMs = max(0, Int((rawSec * 1000).rounded()))
        let posMs = durMs > 0 ? min(rawMs, durMs) : rawMs
        let artist = cleanArtist(c.artist)
        return [
            "status": "track",
            "playing": c.playing,
            "key": "ytm:" + [c.title, artist, c.album].joined(separator: "\n"),
            "title": c.title,
            "artist": artist,
            "album": c.album,
            "duration": durMs,
            "position": posMs,
            "art": art,
            "canSeek": c.commands.contains(24) && durMs > 0,
            "canNext": c.commands.contains(4),
            "canPrev": c.commands.contains(5),
        ]
    }

    // MARK: Conferência silenciosa de abas (só se Automação já estiver liberada, nunca abre popup)

    private func silentTabCheck(_ c: MediaClient) -> Bool? {
        let low = c.bundle.lowercased()
        let isChromium = Self.chromiumIDs.contains(low), isSafari = low == "com.apple.safari"
        guard isChromium || isSafari else { return nil }
        guard let target = NSAppleEventDescriptor(bundleIdentifier: c.bundle).aeDesc else { return nil }
        // askUserIfNeeded = false: jamais dispara pedido de permissão para o navegador
        let perm = AEDeterminePermissionToAutomateTarget(target, typeWildCard, typeWildCard, false)
        guard perm == noErr else { return nil }
        let prop = isSafari ? "name" : "title"
        let script = """
        tell application id "\(c.bundle)"
            set out to ""
            repeat with w in windows
                repeat with t in tabs of w
                    set out to out & (URL of t) & tab & (\(prop) of t) & linefeed
                end repeat
            end repeat
            return out
        end tell
        """
        let p = Process(), out = Pipe()
        p.executableURL = osascript; p.arguments = ["-e", script]; p.standardOutput = out; p.standardError = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return nil }
        let s = String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        p.waitUntilExit()
        guard p.terminationStatus == 0 else { return nil }
        return Self.matchTabs(s, title: c.title, album: c.album, artW: c.artW, artH: c.artH)
    }

    /// Confere a lista "URL\ttítulo" das abas: evita que um vídeo comum do YouTube ganhe só porque há uma aba parada do YouTube Music.
    static func matchTabs(_ listing: String, title: String, album: String, artW: Int, artH: Int) -> Bool {
        let want = title.lowercased()
        var hasYTM = false, matchedYTM = false, matchedOther = false
        for line in listing.split(whereSeparator: \.isNewline) {
            let parts = line.split(separator: "\t", maxSplits: 1, omittingEmptySubsequences: false)
            guard parts.count == 2 else { continue }
            let url = parts[0].lowercased(), tabTitle = parts[1].lowercased()
            let isYTM = url.contains("music.youtube.com")
            if isYTM { hasYTM = true }
            if !want.isEmpty, tabTitle.contains(want) {
                if isYTM { matchedYTM = true } else { matchedOther = true }
            }
        }
        if matchedYTM { return true }
        if matchedOther { return false }
        return hasYTM && !album.isEmpty && isSquare(artW, artH)
    }

    // MARK: Capa (MediaRemote + reserva em alta resolução na busca do iTunes)

    private func resolveArt(_ c: MediaClient) -> String {
        let artist = Self.cleanArtist(c.artist)
        let k = SHA256.hash(data: Data("\(artist)\n\(c.album.isEmpty ? c.title : c.album)".utf8)).prefix(10).map { String(format: "%02x", $0) }.joined()
        if let cached = arts[k] { return cached }
        let local = !c.artFile.isEmpty && FileManager.default.fileExists(atPath: c.artFile) ? URL(fileURLWithPath: c.artFile).absoluteString : ""
        if !local.isEmpty, max(c.artW, c.artH) >= 220 {
            arts[k] = local; Self.prune(); return local
        }
        // sem capa ou miniatura muito pequena: pede 640x640 em segundo plano
        if !artist.isEmpty, asking.insert(k).inserted {
            searchArt("\(artist) \(c.album.isEmpty ? c.title : c.album)") { [weak self] url in
                guard let self else { return }
                if let url { self.arts[k] = url } else { DispatchQueue.main.asyncAfter(deadline: .now() + 30) { self.asking.remove(k) } }
            }
        }
        return local
    }

    private func searchArt(_ q: String, _ done: @escaping (String?) -> Void) {
        var c = URLComponents(string: "https://itunes.apple.com/search")!
        c.queryItems = [.init(name: "term", value: q), .init(name: "entity", value: "song"), .init(name: "limit", value: "1"), .init(name: "country", value: Locale.current.region?.identifier ?? "US")]
        URLSession.shared.dataTask(with: c.url!) { d, _, _ in
            let j = d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? Info }, u = (j?["results"] as? [Info])?.first?["artworkUrl100"] as? String
            DispatchQueue.main.async { done(u.flatMap { $0.hasPrefix("https://") ? $0.replacingOccurrences(of: "100x100", with: "640x640") : nil }) }
        }.resume()
    }

    private static func prune() {
        let k: Set<URLResourceKey> = [.contentModificationDateKey]
        func date(_ u: URL) -> Date { (try? u.resourceValues(forKeys: k))?.contentModificationDate ?? .distantPast }
        let all = ((try? FileManager.default.contentsOfDirectory(at: shelf, includingPropertiesForKeys: Array(k))) ?? [])
            .filter { $0.lastPathComponent.hasPrefix("yt-") }
            .sorted { date($0) > date($1) }
        for u in all.dropFirst(60) { try? FileManager.default.removeItem(at: u) }
    }
}
