import AppKit
import CryptoKit

// MARK: - YouTube Music pelo Now Playing do macOS (via /usr/bin/perl + NowPlaying.dylib)

/// Um cliente informado pelo MediaRemote.
struct MediaClient: Equatable {
    let bundle, name: String, pid: Int
    let playing: Bool
    let title, artist, album: String
    let duration, elapsed, timestamp, rate: Double
    let mediaType, artId: String
    var artFile: String, artW, artH: Int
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
                mediaType: r["mediaType"] as? String ?? "", artId: r["artId"] as? String ?? "",
                artFile: r["artFile"] as? String ?? "", artW: r["artW"] as? Int ?? 0, artH: r["artH"] as? Int ?? 0,
                commands: Set(r["commands"] as? [Int] ?? [])
            )
        }
    }
}

/// Processo persistente do /usr/bin/perl que conversa com o MediaRemote sem abrir processo a cada segundo.
/// Protegido contra SIGPIPE e com espera crescente quando o auxiliar falha.
final class MediaBridge {
    private let q = DispatchQueue(label: "discko.mediaremote")
    private var proc: Process?, input: FileHandle?, output: FileHandle?, buf = Data(), alive = false
    private var failures = 0, retryAfter = Date.distantPast
    private let dylib: String?, artDir: String

    init(artDir: String, dylib: String? = Bundle.main.url(forResource: "NowPlaying", withExtension: "dylib")?.path) {
        signal(SIGPIPE, SIG_IGN)
        self.artDir = artDir
        self.dylib = dylib
    }
    func stop() {
        q.async { [weak self] in self?.close(graceful: true) }
    }
    func ask(_ line: String, _ done: @escaping (Data?) -> Void) {
        q.async { [weak self] in
            guard let self else { DispatchQueue.main.async { done(nil) }; return }
            let d = self.send(line)
            DispatchQueue.main.async { done(d) }
        }
    }
    /// Versão síncrona usada internamente dentro de uma única volta da fila.
    func batch(_ work: @escaping ((String) -> Data?) -> Void) {
        q.async { [weak self] in
            guard let self else { return }
            work { self.send($0) }
        }
    }
    private func recordFailure() {
        failures += 1
        let delay = min(300.0, pow(2.0, Double(min(failures - 1, 8))) * 2.0)
        retryAfter = Date().addingTimeInterval(delay)
    }
    private func start() -> Bool {
        if alive, proc?.isRunning == true { return true }
        close(graceful: false)
        guard Date() >= retryAfter else { return false }
        guard let dylib, FileManager.default.fileExists(atPath: dylib) else { recordFailure(); return false }
        let p = Process(), inp = Pipe(), out = Pipe()
        // evita SIGPIPE se o auxiliar morrer antes da escrita
        _ = fcntl(inp.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        p.executableURL = URL(fileURLWithPath: "/usr/bin/perl")
        p.arguments = ["-MDynaLoader", "-e", "my $l=DynaLoader::dl_load_file($ARGV[0],0) or die; my $s=DynaLoader::dl_find_symbol($l,'np_serve') or die; DynaLoader::dl_install_xsub('main::np_serve',$s); np_serve();", dylib]
        var env = ProcessInfo.processInfo.environment
        env["DISCKO_ART_DIR"] = artDir
        p.environment = env
        p.standardInput = inp; p.standardOutput = out; p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { recordFailure(); return false }
        proc = p; input = inp.fileHandleForWriting; output = out.fileHandleForReading; buf = Data(); alive = true
        return true
    }
    private func writeLine(_ fd: Int32, _ text: String) -> Bool {
        let bytes = Array((text + "\n").utf8)
        return bytes.withUnsafeBytes { raw in
            var off = 0
            while off < raw.count {
                let n = Darwin.write(fd, raw.baseAddress!.advanced(by: off), raw.count - off)
                if n <= 0 { return false }
                off += n
            }
            return true
        }
    }
    private func send(_ line: String) -> Data? {
        guard start(), let input, let output else { return nil }
        guard writeLine(input.fileDescriptor, line) else { close(graceful: false); recordFailure(); return nil }
        let fd = output.fileDescriptor
        while true {
            if let nl = buf.firstIndex(of: 0x0A) {
                let row = buf[..<nl]; buf.removeSubrange(...nl)
                failures = 0; retryAfter = .distantPast
                return Data(row)
            }
            var pfd = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
            let r = poll(&pfd, 1, 2000)
            if r <= 0 { close(graceful: false); recordFailure(); return nil }
            var tmp = [UInt8](repeating: 0, count: 8192)
            let n = Darwin.read(fd, &tmp, tmp.count)
            if n <= 0 { close(graceful: false); recordFailure(); return nil }
            buf.append(contentsOf: tmp[..<n])
        }
    }
    private func close(graceful: Bool) {
        alive = false
        if graceful, let p = proc, p.isRunning, let input {
            _ = writeLine(input.fileDescriptor, "quit")
        }
        try? input?.close()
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
    private static let shelf: URL = {
        let u = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Discko/capas")
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true); return u
    }()
    private let bridge = MediaBridge(artDir: YouTubeMusic.shelf.path)
    private var current: MediaClient?
    private struct ArtProbe { var w = 0, h = 0, file = "", tries = 0, nextAt = Date.distantPast }
    private var probes: [String: ArtProbe] = [:], probeOrder: [String] = []
    private var fallbackArts: [String: String] = [:], asking = Set<String>()
    private var scannedAt = Date.distantPast, discoveredApps: [(bundle: String, url: URL)] = []
    private var lastIdlePoll = Date.distantPast
    /// A pessoa escolheu YouTube Music nos ajustes: sem capa nem álbum, vale a escolha dela.
    var chosen = false

    var bundleID: String { current?.bundle ?? installedApp?.bundle ?? "" }
    /// Há uma faixa aceita agora (tocando ou pausada).
    var hasActiveTrack: Bool { current != nil }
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

    func stop() { current = nil; bridge.stop() }

    func open() {
        if let r = app { r.activate(); return }
        if let u = installedApp?.url { NSWorkspace.shared.openApplication(at: u, configuration: .init()); return }
        if let u = URL(string: "https://music.youtube.com") { NSWorkspace.shared.open(u) }
    }

    func read(_ done: @escaping (Info) -> Void) { read(force: false, done) }

    func read(force: Bool, _ done: @escaping (Info) -> Void) {
        guard anyCandidateRunning else {
            if current != nil { current = nil }
            bridge.stop()
            return done(["status": "idle"])
        }
        // Sem faixa aceita: consulta devagar (a cada 5 s) para não gastar CPU com navegador aberto à toa
        let retryArt = probes.values.contains { $0.w == 0 && $0.tries < 4 && Date() >= $0.nextAt }
        if !force, current == nil, !retryArt, -lastIdlePoll.timeIntervalSinceNow < 5 {
            return done(["status": "idle"])
        }
        lastIdlePoll = Date()
        let extras = discoveredBundles
        let snapProbes = probes
        bridge.batch { [weak self] ask in
            guard let self else { DispatchQueue.main.async { done(["status": "idle"]) }; return }
            guard let data = ask("read") else {
                DispatchQueue.main.async { self.current = nil; done(["status": "idle"]) }
                return
            }
            var clients = MediaClient.decode(data)
            var updates: [(String, ArtProbe)] = []
            let now = Date()
            for i in clients.indices {
                let c = clients[i]
                let dedicated = Self.isDedicated(c.bundle, extraBundles: extras)
                guard !c.title.isEmpty, dedicated || (Self.isBrowser(c.bundle) && !c.artist.isEmpty && !c.mediaType.lowercased().contains("video")) else { continue }
                let sig = Self.artSignature(c)
                var p = snapProbes[sig] ?? ArtProbe()
                if p.w == 0, p.tries < 4, now >= p.nextAt {
                    let mode = dedicated ? 1 : 2
                    if let ad = ask("art \(c.pid) \(c.bundle) \(mode)"),
                       let j = (try? JSONSerialization.jsonObject(with: ad)) as? Info {
                        p.w = j["artW"] as? Int ?? 0
                        p.h = j["artH"] as? Int ?? 0
                        p.file = j["artFile"] as? String ?? ""
                    }
                    if p.w > 0, p.h > 0 {
                        p.tries = 99
                    } else {
                        p.tries += 1
                        let waits = [0.4, 1.0, 2.0, 4.0]
                        p.nextAt = now.addingTimeInterval(waits[min(p.tries - 1, waits.count - 1)])
                    }
                    updates.append((sig, p))
                }
                clients[i].artW = p.w
                clients[i].artH = p.h
                clients[i].artFile = p.file
            }
            DispatchQueue.main.async {
                for (sig, p) in updates { self.rememberProbe(sig, p) }
                let trusted: (MediaClient) -> Bool = { self.chosen && (self.probes[Self.artSignature($0)]?.tries ?? 0) >= 3 }
                guard let chosen = Self.pick(clients, extraBundles: extras, trusted: trusted) else {
                    // trocou de faixa e a capa nova ainda não chegou (~1 s): segura a anterior em vez de esvaziar a sala
                    if let cur = self.current, clients.contains(where: { $0.pid == cur.pid && Self.undecided($0, tries: self.probes[Self.artSignature($0)]?.tries ?? 0) }) {
                        return done(Self.info(from: cur, art: self.resolveArt(cur, allowFallback: false), extraBundles: extras))
                    }
                    self.current = nil
                    return done(["status": "idle"])
                }
                self.current = chosen
                let probeDone = (self.probes[Self.artSignature(chosen)]?.tries ?? 0) >= 4
                let art = self.resolveArt(chosen, allowFallback: probeDone)
                done(Self.info(from: chosen, art: art, extraBundles: extras))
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

    private func rememberProbe(_ sig: String, _ p: ArtProbe) {
        if probes.updateValue(p, forKey: sig) == nil { probeOrder.append(sig) }
        if probeOrder.count > 40 { probes.removeValue(forKey: probeOrder.removeFirst()) }
    }

    // MARK: Classificação pura (testável com amostras gravadas)

    /// Tocando, sem álbum e com a capa a caminho: ainda não dá para dizer se é música ou vídeo.
    static func undecided(_ c: MediaClient, tries: Int) -> Bool {
        c.playing && !c.title.isEmpty && !c.artist.isEmpty && c.album.isEmpty && c.artW == 0 && tries < 4
    }

    static func artSignature(_ c: MediaClient) -> String {
        "\(c.pid)|\(c.bundle)|\(c.title)|\(c.artist)|\(c.album)|\(c.artId)"
    }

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

    /// Nome exibido na sala: "YouTube Music" só para app dedicado; aba comum mostra o nome do navegador.
    static func displayName(for c: MediaClient, extraBundles: Set<String> = []) -> String {
        if isDedicated(c.bundle, extraBundles: extraBundles) { return "YouTube Music" }
        let low = c.bundle.lowercased()
        if low.hasPrefix("app.zen-browser.") { return "Zen" }
        if low.hasPrefix("org.mozilla.") { return "Firefox" }
        if low.hasPrefix("io.gitlab.librewolf") { return "LibreWolf" }
        if low.hasPrefix("one.ablaze.floorp") { return "Floorp" }
        if low.hasPrefix("com.google.chrome") { return "Chrome" }
        if low.hasPrefix("org.chromium.chromium") { return "Chromium" }
        if low.hasPrefix("com.microsoft.edgemac") { return "Edge" }
        if low.hasPrefix("com.brave.browser") { return "Brave" }
        if low.hasPrefix("company.thebrowser.browser") { return "Arc" }
        if low.hasPrefix("com.apple.safari") { return "Safari" }
        if low.hasPrefix("com.vivaldi.vivaldi") { return "Vivaldi" }
        if low.hasPrefix("com.operasoftware.opera") { return "Opera" }
        if low.hasPrefix("com.kagi.kagimacos") { return "Orion" }
        return c.name.isEmpty ? "YouTube Music" : c.name
    }

    /// Decide se o cliente do MediaRemote é música e não um vídeo comum do YouTube ou outra aba.
    static func accept(_ c: MediaClient, extraBundles: Set<String> = [], trusted: Bool = false) -> Bool {
        guard !c.title.isEmpty else { return false }
        if isDedicated(c.bundle, extraBundles: extraBundles) { return true }
        guard isBrowser(c.bundle), !c.artist.isEmpty else { return false }
        if c.mediaType.lowercased().contains("video") { return false }
        // Capa real 1:1 quadrada (YouTube Music envia 544x544; vídeos do YouTube enviam 16:9 ou 4:3)
        // ou álbum preenchido enquanto a capa ainda não chegou.
        // O Zen às vezes não manda nenhum dos dois: aí só vale se a pessoa escolheu YouTube Music (trusted).
        if c.artW > 0, c.artH > 0 { return isSquare(c.artW, c.artH) }
        return !c.album.isEmpty || trusted
    }

    static func pick(_ clients: [MediaClient], extraBundles: Set<String> = [], trusted: (MediaClient) -> Bool = { _ in false }) -> MediaClient? {
        let valid = clients.filter { accept($0, extraBundles: extraBundles, trusted: trusted($0)) }
        func score(_ c: MediaClient) -> Int {
            (c.playing ? 4 : 0) + (isDedicated(c.bundle, extraBundles: extraBundles) ? 2 : 1)
        }
        return valid.max { score($0) < score($1) }
    }

    static func info(from c: MediaClient, now: Double = Date().timeIntervalSince1970, art: String, extraBundles: Set<String> = []) -> Info {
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
            "app": displayName(for: c, extraBundles: extraBundles),
            "source": "youtube",
            "canSeek": c.commands.contains(24) && durMs > 0,
            "canNext": c.commands.contains(4),
            "canPrev": c.commands.contains(5),
        ]
    }

    // MARK: Capa (prefere a capa real do MediaRemote; só recorre ao iTunes se ela não vier)

    private func resolveArt(_ c: MediaClient, allowFallback: Bool) -> String {
        let local = !c.artFile.isEmpty && FileManager.default.fileExists(atPath: c.artFile) ? URL(fileURLWithPath: c.artFile).absoluteString : ""
        if !local.isEmpty, max(c.artW, c.artH) >= 200 {
            Self.prune()
            return local
        }
        guard allowFallback else { return local }
        let artist = Self.cleanArtist(c.artist)
        let k = SHA256.hash(data: Data("\(artist)\n\(c.album.isEmpty ? c.title : c.album)".utf8)).prefix(10).map { String(format: "%02x", $0) }.joined()
        if let cached = fallbackArts[k] { return cached }
        if !artist.isEmpty, asking.insert(k).inserted {
            searchArt("\(artist) \(c.album.isEmpty ? c.title : c.album)") { [weak self] url in
                guard let self else { return }
                if let url { self.fallbackArts[k] = url } else { DispatchQueue.main.asyncAfter(deadline: .now() + 30) { self.asking.remove(k) } }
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
