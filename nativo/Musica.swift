import AppKit

// MARK: - Fontes de música

typealias Info = [String: Any]

/// Roda um programa curto fora da thread principal e devolve (stdout, stderr) na principal.
private let runQueue = DispatchQueue(label: "discko.run", attributes: .concurrent)
/// Comandos vão em fila, para o último valor do volume ser mesmo o último a chegar.
private let commandQueue = DispatchQueue(label: "discko.command")
func run(_ exe: URL, _ args: [String], ordered: Bool = false, limit: Double = 5, done: @escaping (String, String) -> Void) {
    (ordered ? commandQueue : runQueue).async {
        let p = Process(), out = Pipe(), err = Pipe()
        p.executableURL = exe; p.arguments = args
        p.standardOutput = out; p.standardError = err
        do { try p.run() } catch { DispatchQueue.main.async { done("", "\(error)") }; return }
        // uma leitura travada não pode congelar as próximas
        let guardian = DispatchWorkItem { if p.isRunning { p.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + limit, execute: guardian)
        defer { guardian.cancel() }
        let o = String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        let e = String(decoding: err.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        p.waitUntilExit()
        DispatchQueue.main.async { done(o.trimmingCharacters(in: .newlines), e) }
    }
}

enum Command { case playpause, next, previous, seek(Int), volume(Int), shuffle(Bool), repeating(String), like, play(String), playIn(String, String), search(String, String), transfer(String) }

/// Um aparelho do Spotify Connect.
struct Outlet { let id, name, kind: String, active: Bool }

protocol Source: AnyObject {
    var bundleID: String { get }
    var app: NSRunningApplication? { get }
    var installed: URL? { get }
    func open()
    func read(_ done: @escaping (Info) -> Void)
    func send(_ c: Command, done: @escaping () -> Void)
}
extension Source {
    var app: NSRunningApplication? { NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first { !$0.isTerminated } }
    var installed: URL? { NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) }
    func open() { if let u = installed { NSWorkspace.shared.openApplication(at: u, configuration: .init()) } }
    /// Com o app fechado, só dar o play ou escolher um disco abre ele. Volume, pular e o resto não acordam ninguém.
    func wake(for c: Command, _ done: @escaping () -> Void) {
        let resume: Bool
        switch c { case .playpause: resume = true; case .play, .playIn, .search: resume = false; default: return done() }
        guard let u = installed else { return done() }
        let how = NSWorkspace.OpenConfiguration(); how.activates = false
        NSWorkspace.shared.openApplication(at: u, configuration: how) { [weak self] _, e in DispatchQueue.main.async { e == nil ? self?.settle(20) { up in
            guard let self, up else { return done() }
            // ele pode já ter voltado tocando
            if resume { self.read { $0["playing"] as? Bool == true ? done() : self.send(c, done: done) } } else { self.send(c, done: done) }
        } : done() } }
    }
    /// Espera o app terminar de abrir e responder.
    private func settle(_ left: Int, _ done: @escaping (Bool) -> Void) {
        guard left > 0 else { return done(false) }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
            guard let self else { return }
            guard app?.isFinishedLaunching == true else { return settle(left - 1, done) }
            let brief = bundleID == "com.apple.Music" // o Música volta sempre sem faixa: não adianta esperar
            read { $0["status"] as? String == "track" || left < (brief ? 19 : 14) ? done(self.app != nil) : self.settle(left - 1, done) }
        }
    }
}

/// Spotifast: usa a linha de comando que vem no próprio app. Não abre o Spotify nem pede permissão.
final class Spotifast: Source {
    let bundleID = "rocks.spotifast.Spotifast"
    func read(_ done: @escaping (Info) -> Void) {
        guard let exe = app?.executableURL else { return done(["status": "idle"]) }
        run(exe, ["now-playing", "--raw"]) { out, _ in
            // state, title, artists, album, position_ms, duration_ms, volume, shuffle, repeat, art_url, saved, device
            let f = out.components(separatedBy: "\t")
            guard f.count >= 10, !f[1].isEmpty else { return done(["status": "idle"]) }
            done(["status": "track", "playing": f[0] == "playing", "key": f[1...3].joined(separator: "\n") + f[5], "title": f[1], "artist": f[2],
                  "album": f[3], "position": Int(f[4]) ?? 0, "duration": Int(f[5]) ?? 0, "volume": Int(f[6]) ?? 50, "shuffle": f[7] == "on", "repeat": f[8],
                  "art": f[9].hasPrefix("https://") ? f[9] : "", "liked": f.count > 10 && f[10] == "yes", "device": f.count > 11 ? Self.short(f[11]) : ""])
        }
    }
    /// "Spotifast Soloist (1274f1ff)" → "Spotifast Soloist"
    private static func short(_ n: String) -> String { n.replacing(#/\s*\([0-9a-f]{8}\)$/#, with: "") }
    func devices(_ done: @escaping ([Outlet]) -> Void) {
        guard let exe = app?.executableURL else { return done([]) }
        run(exe, ["devices", "--raw"]) { out, _ in
            done((try? JSONSerialization.jsonObject(with: Data(out.utf8)) as? [Info] ?? [])?.compactMap { d in
                guard let i = d["id"] as? String, let n = d["name"] as? String else { return nil }
                return Outlet(id: i, name: Self.short(n), kind: d["kind"] as? String ?? "", active: d["active"] as? Bool ?? false)
            } ?? [])
        }
    }
    func send(_ c: Command, done: @escaping () -> Void) {
        guard let exe = app?.executableURL else { return wake(for: c, done) }
        let args: [String]
        switch c {
        case .playpause: args = ["play-pause"]
        case .next: args = ["next"]
        case .previous: args = ["previous"]
        case .seek(let ms): args = ["seek-to", String(ms / 1000)]
        case .volume(let v): args = ["volume", String(v)]
        case .shuffle(let on): args = ["shuffle", on ? "on" : "off"]
        case .repeating(let m): args = ["repeat", m]
        case .like: args = ["like"]
        case .play(let uri), .playIn(let uri, _): args = ["play-uri", uri]
        case .search(let q, let kind): args = ["play-search", "--kind", kind, "--", q]
        case .transfer(let id): args = ["transfer", id]
        }
        run(exe, args, ordered: true) { _, _ in done() }
    }
}

/// App oficial do Spotify, por eventos do macOS.
final class Spotify: Source {
    let bundleID = "com.spotify.client"
    private let line = DispatchQueue(label: "discko.spotify")
    func read(_ done: @escaping (Info) -> Void) {
        guard let r = Remote(app) else { return done(["status": "idle"]) }
        line.async { let i = Self.ask(r); DispatchQueue.main.async { done(i) } }
    }
    private static func ask(_ r: Remote) -> Info {
        let (p, e) = r.get(Remote.property("pPlS"), wait: 40)
        if e == -1743 { return ["status": "denied"] }
        guard let p, Remote.word(p.enumCodeValue) != "kPSS" else { return ["status": "idle"] }
        let t = Remote.property("pTrk"); func text(_ k: String) -> String { r.get(k, of: t)?.stringValue ?? "" }
        for _ in 0..<2 {
            let id = text("ID  "), art = text("aUrl"); guard !id.isEmpty else { break }
            let i: Info = ["status": "track", "playing": Remote.word(p.enumCodeValue) == "kPSP", "key": id, "title": text("pnam"), "artist": text("pArt"), "album": text("pAlb"),
                           "duration": Int(r.get("pDur", of: t)?.int32Value ?? 0), "position": Int((r.get("pPos")?.doubleValue ?? 0) * 1000), "art": art.hasPrefix("https://") ? art : "",
                           "volume": Int(r.get("pVol")?.int32Value ?? 50), "shuffle": r.get("pShu")?.booleanValue ?? false, "repeat": r.get("pRep")?.booleanValue == true ? "context" : "off"]
            if text("ID  ") == id { return i } // trocou de música no meio da leitura: lê de novo
        }
        return ["status": "idle"]
    }
    func send(_ c: Command, done: @escaping () -> Void) {
        guard let r = Remote(app) else { return wake(for: c, done) }
        let act: () -> Void
        switch c {
        case .playpause: act = { r.send("spfy", "PlPs") }
        case .next: act = { r.send("spfy", "Next") }
        case .previous: act = { r.send("spfy", "Prev") }
        case .seek(let ms): act = { r.set("pPos", .init(double: Double(ms) / 1000)) }
        case .volume(let v): act = { r.set("pVol", .init(int32: Int32(v))) }
        case .shuffle(let on): act = { r.set("pShu", .init(boolean: on)) }
        case .repeating(let m): act = { r.set("pRep", .init(boolean: m != "off")) }
        case .play(let uri): act = { r.send("spfy", "PCtx", .init(string: uri)) }
        case .playIn(let uri, let c): act = { r.send("spfy", "PCtx", .init(string: uri), context: c) }
        case .like, .transfer: return done() // o Spotify não oferece isso para outros apps
        case .search(let q, _): // nem a busca: abre a dele
            if let e = q.addingPercentEncoding(withAllowedCharacters: .alphanumerics), let u = URL(string: "spotify:search:" + e), let at = installed { NSWorkspace.shared.open([u], withApplicationAt: at, configuration: NSWorkspace.OpenConfiguration()) }
            return done()
        }
        line.async { act(); DispatchQueue.main.async(execute: done) }
    }
}

/// Últimos álbuns: o que o Discko viu tocar (na hora, mesmo pulando) + o histórico do Spotifast,
/// que só registra uma música depois de uns 30 s. Tudo fica neste Mac.
final class Recents {
    private let file = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("me.paolino.spotifast/history.json")
    private var stamp: Date?, past: [Info] = []
    private var own = UserDefaults.standard.array(forKey: "recentes") as? [Info] ?? []

    /// Anota a faixa atual. Devolve true quando a lista mudou.
    func note(_ s: Info) -> Bool {
        guard s["status"] as? String == "track", let key = s["key"] as? String, let album = s["album"] as? String, !album.isEmpty,
              let art = s["art"] as? String, !art.isEmpty else { return false }
        let again = own.first?["key"] as? String == key
        if again, own.first?["art"] as? String == art { return false }
        let at = again ? own.removeFirst()["at"] ?? "" : Date().ISO8601Format()
        own.insert(["key": key, "album": album, "artist": s["artist"] ?? "", "title": s["title"] ?? "", "art": art, "at": at,
                    "uri": key.hasPrefix("spotify:track:") ? key : ""], at: 0)
        own = Array(own.prefix(12))
        UserDefaults.standard.set(own, forKey: "recentes")
        return true
    }

    /// Do mais recente para o mais antigo, um por álbum.
    var list: [Info] {
        func text(_ i: Info, _ k: String) -> String { (i[k] as? String ?? "").lowercased() }
        var seen = Set<String>(), out: [Info] = []
        for var row in (own + past).sorted(by: { ($0["at"] as? String ?? "") > ($1["at"] as? String ?? "") }) where out.count < 6 {
            guard seen.insert(text(row, "album")).inserted else { continue }
            if text(row, "uri").isEmpty, let twin = past.first(where: { text($0, "album") == text(row, "album") && text($0, "title") == text(row, "title") }) { row["uri"] = twin["uri"] }
            out.append(row)
        }
        return out
    }

    /// Relê o histórico só quando o arquivo mudou.
    func changed(_ done: @escaping () -> Void) {
        guard let d = (try? FileManager.default.attributesOfItem(atPath: file.path))?[.modificationDate] as? Date, d != stamp else { return }
        stamp = d
        DispatchQueue.global(qos: .utility).async { [file] in
            guard let data = try? Data(contentsOf: file), let rows = try? JSONSerialization.jsonObject(with: data) as? [Info] else { return }
            var seen = Set<String>(), out: [Info] = []
            for row in rows where out.count < 12 {
                guard let t = row["track"] as? Info, let album = t["album"] as? Info, let name = album["name"] as? String, !name.isEmpty,
                      let art = (album["images"] as? [Info])?.first?["url"] as? String, art.hasPrefix("https://"), seen.insert(name.lowercased()).inserted else { continue }
                out.append(["album": name, "artist": (t["artists"] as? [Info])?.first?["name"] as? String ?? "", "title": t["name"] as? String ?? "",
                            "art": art, "uri": t["uri"] as? String ?? "", "at": row["played_at"] as? String ?? ""])
            }
            DispatchQueue.main.async { self.past = out; done() }
        }
    }
}

/// O DJ do Spotify no Spotifast. Enquanto ele fala não há faixa nenhuma, e o Spotifast mostra a anterior como pausada;
/// aqui isso vira "DJ X falando", com o disco girando.
final class DJ {
    static let uri = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq"
    /// Capa do DJ, quando ele está na biblioteca.
    var art = ""
    private let file: URL
    private(set) var on = false
    /// A lista que está tocando no Spotifast, pelo que ele anotou por último.
    private(set) var context = ""
    private var stamp: Date?, kick = Date.distantPast, stopped = false, since: Date?, heard: Info?, heardAt = Date.distantPast
    init(_ f: URL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("me.paolino.spotifast/session.json")) { file = f }

    /// O que o Discko mandou: pular ou chamar o DJ costuma trazer uma fala; pausar encerra.
    func sent(_ c: Command) {
        switch c {
        case .play(let u): on = u == Self.uri; since = nil; stopped = false; if on { kick = Date() }
        case .playIn, .search: on = false; since = nil
        case .next, .previous: if on { kick = Date(); stopped = false }
        case .playpause: stopped = since != nil || heard?["playing"] as? Bool == true; since = nil
        default: break
        }
    }
    /// Só o nome da lista que está tocando; o arquivo é relido quando muda.
    private func look() {
        guard let d = (try? FileManager.default.attributesOfItem(atPath: file.path))?[.modificationDate] as? Date, d != stamp, d > kick else { return }
        stamp = d; guard let j = (try? Data(contentsOf: file)).flatMap({ try? JSONSerialization.jsonObject(with: $0) }) as? Info else { return }
        context = j["last_context"] as? String ?? ""; on = context == Self.uri
    }
    func read(_ i: Info, at t: Date = Date()) -> Info {
        look(); let was = heard, gap = t.timeIntervalSince(heardAt); var i = i
        heard = i; heardAt = t
        guard on else { since = nil; return i }
        i["dj"] = true
        if i["playing"] as? Bool == true { since = nil; stopped = false; return i }
        if stopped { return i }
        if since == nil {
            // a música acabou sozinha, ou alguém pulou: é ele falando. Parou no meio: foi pausa
            let ended = was?["playing"] as? Bool == true && gap < 12 && Double(was?["position"] as? Int ?? 0) + gap * 1000 > Double(was?["duration"] as? Int ?? 0) - 8000
            if ended || t.timeIntervalSince(kick) < 8 { since = t }
        }
        guard let since, t.timeIntervalSince(since) < 45 else { return i }
        return ["status": "track", "playing": true, "key": "dj", "title": "DJ X", "artist": tr("Falando agora"), "album": "", "position": 0, "duration": 0, "volume": i["volume"] ?? was?["volume"] ?? 50,
                "shuffle": false, "repeat": "off", "art": art.isEmpty ? i["art"] ?? was?["art"] ?? "" : art, "device": i["device"] ?? "", "dj": true, "talk": true]
    }
}

/// Ir direto a uma música lá na frente da fila. A sala já mostra a escolhida e fica nela;
/// as do meio passam por trás, sem aparecer.
final class Jump {
    private var path: [Info] = [], left = 0, shown: Info?, alias: (key: String, look: Info)?
    private var turn = 0, sent = Date.distantPast, stuck: (title: String, since: Date)?, retried = false, waiting = false
    var next: () -> Void = {}
    /// Espaço entre um pulo e outro: menos que isso o app de música perde algum.
    var gap = 0.25
    var active: Bool { shown != nil }

    /// `rows`: as músicas até a escolhida, inclusive. `direct` tenta ir sem passar por elas e diz se conseguiu.
    func go(_ rows: [Info], from s: Info, direct: ((@escaping (Bool) -> Void) -> Void)? = nil) {
        guard let x = rows.last else { return }
        let busy = active
        path = busy ? path + rows : rows; left += rows.count; retried = false; stuck = nil; sent = Date()
        var i = s; for k in ["title", "artist", "album", "art"] { i[k] = x[k] ?? "" }
        i["key"] = x["uri"] ?? ""; i["duration"] = x["ms"] ?? 0; i["position"] = 0; i["playing"] = true; i["status"] = "track"; i["liked"] = nil; i["talk"] = nil
        shown = i; alias = nil
        if busy { return } // o que já estava andando segue até a nova
        guard let direct else { return step() }
        waiting = true; let mine = turn
        direct { [weak self] ok in
            guard let self, turn == mine else { return }
            waiting = false; sent = Date()
            if ok { left = max(0, left - rows.count) } // quem clicou em outra no meio tempo ainda tem o resto
            step()
        }
    }
    func cancel() { turn += 1; left = 0; shown = nil; path = []; waiting = false }
    private func step() {
        guard left > 0 else { return }
        left -= 1; sent = Date(); next(); let mine = turn
        DispatchQueue.main.asyncAfter(deadline: .now() + gap) { [weak self] in if let self, turn == mine { step() } }
    }
    /// O que a sala mostra para esta leitura.
    func look(_ s: Info, at t: Date = Date()) -> Info {
        let key = s["key"] as? String ?? "", title = s["title"] as? String ?? ""
        guard let i = shown else {
            guard let a = alias else { return s }
            guard a.key == key else { alias = nil; return s }
            return s.merging(a.look) { $1 } // mesma música com outro nome de chave: não troca o disco de novo
        }
        guard s["status"] as? String == "track", s["closed"] as? Bool != true else { cancel(); return s }
        let still = left == 0 && !waiting
        if still, title == i["title"] as? String, s["talk"] == nil {
            var a: Info = ["key": i["key"] ?? key]; if let u = i["art"] as? String, !u.isEmpty { a["art"] = u }
            cancel(); alias = (key, a); return s.merging(a) { $1 }
        }
        if stuck?.title != title { stuck = (title, t) }
        if still, t.timeIntervalSince(sent) > 1.5 {
            // parou antes da hora: completa o que faltou, uma vez
            if !retried, let since = stuck?.since, t.timeIntervalSince(since) > 1.5, let at = path.lastIndex(where: { $0["title"] as? String == title }), at < path.count - 1 {
                retried = true; left = path.count - 1 - at; step()
            } else if s["talk"] != nil || t.timeIntervalSince(sent) > 5 { cancel(); return s } // não chegou: mostra a verdade
        }
        var o = i; for k in ["volume", "app", "device", "shuffle", "repeat", "dj", "closed"] { o[k] = s[k] }
        return o
    }
}

/// Escolhe a fonte. No automático, quem estiver tocando ganha (Spotifast tem prioridade entre os que tocam).
final class Player {
    let fast = Spotifast(), official = Spotify(), apple = AppleMusic(), yt = YouTubeMusic()
    private var all: [Source] { [fast, official, apple, yt] }
    var onChange: ((Info) -> Void)?
    let dj = DJ()
    private var active: Source?, pending = false, ticks = 0
    /// Janela coberta ou escondida: lê a cada 5 s em vez de 1 s.
    var relaxed = false { didSet { if oldValue && !relaxed { refresh(force: true) } } }
    private var beats = 0, lively = Date()
    /// Parada há um tempinho: pergunta na metade do ritmo. Com o Spotifast na frente não, porque ele não avisa quando dão o play.
    private var idle: Bool { -lively.timeIntervalSinceNow > 10 && NSWorkspace.shared.frontmostApplication?.bundleIdentifier != fast.bundleID }
    /// Última faixa tocada: fechar o app de música só pausa a sala, e ela continua no prato da próxima vez.
    private var held: Info? = UserDefaults.standard.dictionary(forKey: "ultima"), heldAt = Date()
    private func keep(_ i: Info) {
        if i["key"] as? String != held?["key"] as? String || i["art"] as? String != held?["art"] as? String { UserDefaults.standard.set(i, forKey: "ultima") }
        held = i; heldAt = Date()
    }
    /// A faixa guardada, parada onde estava. Só vale para o app que a pessoa escolheu.
    private func resting(_ from: Source?) -> (Info, Source)? {
        guard var h = held, let s = all.first(where: { sourceID($0) == h["source"] as? String || name($0) == h["app"] as? String }), s is YouTubeMusic || s.installed != nil, from == nil || from === s else { return nil }
        if h["playing"] as? Bool == true { h["position"] = min((h["position"] as? Int ?? 0) + Int(Date().timeIntervalSince(heldAt) * 1000), h["duration"] as? Int ?? 0); h["playing"] = false; held = h }
        return (h, s)
    }
    private func sourceID(_ s: Source) -> String { s is Spotify ? "spotify" : s is AppleMusic ? "music" : s is YouTubeMusic ? "youtube" : "spotifast" }
    private func name(_ s: Source) -> String { s is Spotify ? "Spotify" : s is AppleMusic ? "Apple Music" : s is YouTubeMusic ? "YouTube Music" : "Spotifast" }
    var choice: String { UserDefaults.standard.string(forKey: "source") ?? "auto" }
    func stop() { yt.stop() }

    func start() {
        DistributedNotificationCenter.default().addObserver(forName: .init("com.spotify.client.PlaybackStateChanged"), object: nil, queue: .main) { [weak self] _ in self?.refresh(force: true) }
        DistributedNotificationCenter.default().addObserver(forName: .init("com.apple.Music.playerInfo"), object: nil, queue: .main) { [weak self] n in
            self?.apple.noted = n.userInfo ?? [:]; self?.refresh(force: true)
        }
        // fechou o app de música: a sala pausa na hora
        for n in [NSWorkspace.didTerminateApplicationNotification, NSWorkspace.didLaunchApplicationNotification] {
            NSWorkspace.shared.notificationCenter.addObserver(forName: n, object: nil, queue: .main) { [weak self] n in
                guard let self, let id = (n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication)?.bundleIdentifier,
                      [fast.bundleID, official.bundleID, apple.bundleID].contains(id) || YouTubeMusic.isDedicated(id) || YouTubeMusic.isBrowser(id) else { return }
                refresh(force: true)
            }
        }
        let timer = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
            guard let self else { return }
            self.beats += 1
            if self.beats % (self.relaxed ? 5 : self.idle ? 2 : 1) == 0 { self.refresh() }
        }
        timer.tolerance = 0.2
        RunLoop.main.add(timer, forMode: .common)
        refresh(force: true)
    }

    func refresh(force: Bool = false) {
        guard !pending else { return }
        pending = true; ticks += 1
        let slow = force || ticks % 3 == 0
        func emit(_ i: Info, _ s: Source?) {
            pending = false; active = s
            var i = i
            if i["status"] as? String == "idle", let (h, from) = resting(choice == "auto" ? nil : target) { i = h; active = from }
            if s !== fast, i["dj"] != nil { i["dj"] = nil }
            if (i["app"] as? String ?? "").isEmpty { i["app"] = name(target) }
            i["source"] = sourceID(target); i["closed"] = target.app == nil
            if i["status"] as? String == "track", i["talk"] == nil { if i["playing"] as? Bool == true || held?["key"] as? String != i["key"] as? String { keep(i) } else { held = i } }
            if i["playing"] as? Bool == true { lively = Date() }
            onChange?(i)
        }
        yt.chosen = choice == "youtube"
        if choice == "youtube" {
            return yt.read(force: force) { emit($0, self.yt) }
        }
        if let only: Source = choice == "spotify" ? official : choice == "music" ? apple : nil {
            yt.stop()
            guard slow else { pending = false; return }
            return only.read { emit($0, only) }
        }
        fast.read { raw in
            let a = self.fast.app == nil ? raw : self.dj.read(raw), hasTrack = a["status"] as? String == "track"
            if self.choice == "spotifast" || a["playing"] as? Bool == true { self.yt.stop(); return emit(a, self.fast) }
            var others: [Source] = ([self.official, self.apple] as [Source]).filter { $0.app != nil }
            if self.yt.anyCandidateRunning { others.append(self.yt) } else { self.yt.stop() }
            guard !others.isEmpty else { return emit(a, hasTrack ? self.fast : nil) }
            guard slow || self.yt.hasActiveTrack else { self.pending = false; return }
            // quem estiver tocando ganha; ninguém tocando, fica quem já estava ativo (ou o primeiro com faixa)
            let rank = { (x: Info?, s: Source?) -> Int in
                guard x?["status"] as? String == "track" else { return x?["status"] as? String == "denied" ? 1 : 0 }
                return s === self.active ? 3 : 2
            }
            func ask(_ i: Int, _ best: (Info, Source)?) {
                guard i < others.count else { return best.map { emit($0.0, $0.1) } ?? emit(a, nil) }
                let src = others[i]
                let step: (Info) -> Void = { b in
                    if b["playing"] as? Bool == true {
                        if !(src is YouTubeMusic) { self.yt.stop() }
                        return emit(b, src)
                    }
                    ask(i + 1, rank(b, src) > rank(best?.0, best?.1) ? (b, src) : best)
                }
                if let y = src as? YouTubeMusic { y.read(force: force, step) } else { src.read(step) }
            }
            ask(0, hasTrack ? (a, self.fast) : nil)
        }
    }

    private var target: Source {
        if choice == "music" { return apple }
        if choice == "spotify" { return official }
        if choice == "spotifast" { return fast }
        if choice == "youtube" { return yt }
        if let active { return active }
        return ([fast, official, apple, yt] as [Source]).first { $0.installed != nil } ?? fast
    }
    /// O app do Spotify não deixa buscar de fora: quem busca é a conta, se estiver ligada.
    var cannotSearch: Bool { target is Spotify }
    /// O Spotifast toca uma faixa solta; quem toca dentro da playlist é a conta.
    var needsAccountForContext: Bool { target is Spotifast && target.app != nil }
    /// Só o Spotifast e o Spotify entendem endereços spotify:.
    var speaksSpotify: Bool { target is Spotifast || target is Spotify }
    func send(_ c: Command) {
        if case .volume = c { return target.send(c) {} }
        lively = Date(); if target is Spotifast { dj.sent(c) }
        target.send(c) { [weak self] in
            for d in [0.15, 0.7] { DispatchQueue.main.asyncAfter(deadline: .now() + d) { self?.refresh(force: true) } }
        }
    }
    func open() { target.open() }
    /// Abre a página no app, sem mexer no que está tocando.
    func open(at uri: String?) {
        guard let uri, let u = URL(string: uri), let app = target.app, let exe = app.executableURL else { return open() }
        if target is Spotifast { return run(exe, [uri]) { [weak self] _, _ in self?.open() } }
        guard target is Spotify, let at = target.installed else { return open() }
        NSWorkspace.shared.open([u], withApplicationAt: at, configuration: NSWorkspace.OpenConfiguration())
    }
}

