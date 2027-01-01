import AppKit
import CryptoKit
import Network
import Security

/// Optional link to the Spotify account, for the queue and search. Each person uses their own Client ID.
/// Signs in through the browser (PKCE): Discko never sees the password and only keeps the refresh token, in the macOS Keychain.
final class Account {
    /// The same address Spotifast asks people to register. With PKCE, Spotify accepts another port as long as the path matches.
    static let redirect = "http://127.0.0.1:8989/login"
    static let scopes = "user-read-playback-state user-modify-playback-state playlist-read-private playlist-read-collaborative"
    private let login = "https://accounts.spotify.com", api = "https://api.spotify.com/v1", prefs = UserDefaults.standard
    private let net: URLSession = {
        let c = URLSessionConfiguration.ephemeral; c.urlCache = nil; c.timeoutIntervalForRequest = 15; c.httpAdditionalHeaders = ["User-Agent": "Discko"]; return URLSession(configuration: c)
    }()
    /// Fires when it connects, disconnects or fails.
    var changed: () -> Void = {}
    private(set) var note = ""
    private(set) var on: Bool { get { prefs.bool(forKey: "conta") } set { prefs.set(newValue, forKey: "conta") } }
    var client: String { prefs.string(forKey: "clientID") ?? "" }

    /// The Client ID is public, not a password. It is only read when the connect window opens.
    static var fromSpotifast: String? {
        let f = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("me.paolino.spotifast/settings.json")
        let id = ((try? Data(contentsOf: f)).flatMap { try? JSONSerialization.jsonObject(with: $0) as? Info })?["web_client_id"] as? String
        return id.flatMap { valid($0) ? $0 : nil }
    }
    static func valid(_ id: String) -> Bool { id.wholeMatch(of: #/[0-9a-f]{32}/#) != nil }

    // MARK: Sign in

    private var door: NWListener?, verifier = "", state = "", back = "", tries = 0
    private static func random(_ n: Int) -> String { var b = [UInt8](repeating: 0, count: n); _ = SecRandomCopyBytes(kSecRandomDefault, n, &b); return url(Data(b)) }
    private static func url(_ d: Data) -> String { d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "") }

    func connect(_ id: String) {
        guard Self.valid(id) else { return say("O Client ID tem 32 letras e números. Confira se copiou inteiro.") }
        prefs.set(id, forKey: "clientID"); door?.cancel(); door = nil
        verifier = Self.random(48); state = Self.random(16); listen(8989)
    }
    /// Waits for the browser's answer, on this Mac only. Port taken: uses any other.
    private func listen(_ port: UInt16) {
        let p = NWParameters.tcp; p.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: port) ?? .any)
        guard let l = try? NWListener(using: p) else { return port == 0 ? say("Não consegui abrir a porta de resposta.") : listen(0) }
        door = l; tries += 1; let mine = tries
        l.newConnectionHandler = { [weak self] c in self?.answer(c) }
        l.stateUpdateHandler = { [weak self, weak l] s in
            guard let self, let l, l === door else { return }
            switch s {
            case .ready:
                back = "http://127.0.0.1:\(l.port?.rawValue ?? port)/login"
                var c = URLComponents(string: login + "/authorize")!
                c.queryItems = [("client_id", client), ("response_type", "code"), ("redirect_uri", back), ("state", state), ("scope", Self.scopes), ("code_challenge_method", "S256"),
                                ("code_challenge", Self.url(Data(SHA256.hash(data: Data(verifier.utf8)))))].map { URLQueryItem(name: $0.0, value: $0.1) }
                say("Autorize no navegador que abriu…"); NSWorkspace.shared.open(c.url!)
            case .failed: l.cancel(); door = nil; port == 0 ? say("Não consegui abrir a porta de resposta.") : listen(0)
            default: break
            }
        }
        l.start(queue: .main)
        DispatchQueue.main.asyncAfter(deadline: .now() + 300) { [weak self] in guard let self, tries == mine, door != nil else { return }; door?.cancel(); door = nil; say("Passou do tempo. Tente de novo.") }
    }
    private func answer(_ c: NWConnection) {
        c.start(queue: .main)
        c.receive(minimumIncompleteLength: 1, maximumLength: 16384) { [weak self] d, _, _, _ in
            let path = d.flatMap { String(decoding: $0, as: UTF8.self).split(separator: " ").dropFirst().first.map(String.init) } ?? "", u = URLComponents(string: path)
            func q(_ n: String) -> String? { u?.queryItems?.first { $0.name == n }?.value }
            // only the answer to the request sent from here counts
            guard let self, door != nil, u?.path == "/login", q("state") == state else { return reply("404 Not Found", "") }
            door?.cancel(); door = nil
            guard let code = q("code") else { reply("200 OK", tr("Tudo bem, nada foi conectado.")); return say("Você não autorizou. É só tentar de novo quando quiser.") }
            reply("200 OK", tr("Conectado. Pode voltar pro Discko."))
            say("Conectando…")
            token(["grant_type": "authorization_code", "code": code, "redirect_uri": back, "client_id": client, "code_verifier": verifier]) { [weak self] ok in
                guard let self else { return }
                if ok { on = true; say("") } else if note == "Conectando…" { say("O Spotify recusou a conexão. Confira o Client ID e tente de novo.") }
            }
            func reply(_ code: String, _ text: String) {
                let body = "<!doctype html><meta charset=utf-8><title>Discko</title><body style=\"background:#171210;color:#f3e6d4;font:600 22px -apple-system;display:grid;place-items:center;height:90vh\">\(text)"
                c.send(content: Data("HTTP/1.1 \(code)\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)".utf8), completion: .contentProcessed { _ in c.cancel() })
            }
        }
    }
    private func say(_ t: String) { note = t; changed() }
    func disconnect(_ why: String = "") { on = false; access = ""; renewal = nil; keys.async { Vault.store(nil) }; say(why) }

    // MARK: Keys

    private var access = "", until = Date.distantPast, renewal: String?, waiting: [(Bool) -> Void] = [], pause = Date.distantPast
    private let keys = DispatchQueue(label: "discko.keychain")
    /// Right before switching versions: the new one can't read the old one's Keychain items.
    func handOver() { guard on else { return }; keys.sync { Vault.handOver() } }

    private func token(_ form: [String: String], _ done: @escaping (Bool) -> Void) {
        var r = URLRequest(url: URL(string: login + "/api/token")!), c = URLComponents(); r.httpMethod = "POST"
        c.queryItems = form.map { URLQueryItem(name: $0.key, value: $0.value) }
        r.httpBody = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B").data(using: .utf8); r.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        net.dataTask(with: r) { [weak self] d, _, _ in
            let j = d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? Info }
            DispatchQueue.main.async {
                guard let self else { return }
                if let a = j?["access_token"] as? String {
                    self.access = a; self.until = Date(timeIntervalSinceNow: (j?["expires_in"] as? Double ?? 3600) - 60)
                    if let s = j?["scope"] as? String { self.prefs.set(s, forKey: "escopo") }
                    if let n = j?["refresh_token"] as? String { self.renewal = n; self.keys.async { Vault.store(n) } }
                    return done(true)
                }
                // the authorization lasts 180 days
                if self.on, j?["error"] as? String == "invalid_grant" { self.disconnect("A autorização venceu. Conecte de novo.") }
                done(false)
            }
        }.resume()
    }
    /// One refresh at a time; whoever asks meanwhile waits for the same one.
    private func ready(_ done: @escaping (Bool) -> Void) {
        guard on else { return done(false) }
        if !access.isEmpty, until > Date() { return done(true) }
        waiting.append(done); guard waiting.count == 1 else { return }
        func finish(_ ok: Bool) { let w = waiting; waiting = []; w.forEach { $0(ok) } }
        func renew(_ t: String) { token(["grant_type": "refresh_token", "refresh_token": t, "client_id": client], finish) }
        if let renewal { return renew(renewal) }
        keys.async { // macOS may ask for permission here: don't freeze the room
            let t = Vault.stored()
            DispatchQueue.main.async { guard let t else { finish(false); return self.disconnect("Não achei a autorização nas Chaves. Conecte de novo.") }; self.renewal = t; renew(t) }
        }
    }

    // MARK: Requests

    private func call(_ path: String, _ query: [String: String] = [:], post: Bool = false, put: Info? = nil, again: Bool = true, _ done: @escaping (Int, Info?) -> Void) {
        guard pause < Date() else { return done(429, nil) }
        ready { [self] ok in
            guard ok else { return done(0, nil) }
            var c = URLComponents(string: api + path)!; if !query.isEmpty { c.queryItems = query.map { URLQueryItem(name: $0.key, value: $0.value) } }
            c.percentEncodedQuery = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
            var r = URLRequest(url: c.url!); r.httpMethod = put != nil ? "PUT" : post ? "POST" : "GET"
            if let put { r.httpBody = try? JSONSerialization.data(withJSONObject: put); r.setValue("application/json", forHTTPHeaderField: "Content-Type") }
            r.setValue("Bearer " + access, forHTTPHeaderField: "Authorization")
            net.dataTask(with: r) { [weak self] d, resp, _ in
                let h = resp as? HTTPURLResponse, j = d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? Info }
                DispatchQueue.main.async {
                    guard let self else { return }
                    let code = h?.statusCode ?? 0
                    if code == 401, again { self.access = ""; return self.call(path, query, post: post, put: put, again: false, done) }
                    if code == 429 { self.pause = Date(timeIntervalSinceNow: max(30, Double(h?.value(forHTTPHeaderField: "Retry-After") ?? "") ?? 600)) } // the limit is shared with Spotifast: back off
                    done(code, j)
                }
            }.resume()
        }
    }
    /// (title playing now, up next). nil: couldn't find out.
    func queue(_ done: @escaping (String, [Info]?) -> Void) {
        call("/me/player/queue") { code, j in
            guard code == 200, let j else { return done("", nil) }
            done((j["currently_playing"] as? Info)?["name"] as? String ?? "", (j["queue"] as? [Any] ?? []).compactMap { ($0 as? Info).flatMap(Playlists.item) }.enumerated().map { n, i in i.merging(["hop": n + 1]) { $1 } })
        }
    }
    func add(_ uri: String, _ done: @escaping (Bool) -> Void) { call("/me/player/queue", ["uri": uri], post: true) { c, _ in done((200..<300).contains(c)) } }
    /// Old logins didn't ask to read private playlists.
    private var reads: Bool { (prefs.string(forKey: "escopo") ?? "").contains("playlist-read-private") }
    /// Tracks of a playlist or album; records of an artist.
    func tracks(_ uri: String, from: Int, _ done: @escaping (Fetch) -> Void) {
        let p = uri.split(separator: ":").map(String.init); guard p.count == 3 else { return done(.foreign) }
        let (path, most) = p[1] == "playlist" ? ("/playlists/\(p[2])/items", 100) : p[1] == "album" ? ("/albums/\(p[2])/tracks", 50) : ("/artists/\(p[2])/albums", 10)
        call(path, ["limit": "\(most)", "offset": "\(from)"]) { [weak self] code, j in
            guard let self, on else { return done(.login) }
            guard code == 200, let j else { return done(code == 403 || code == 404 ? (p[1] == "playlist" && !reads ? .login : .foreign) : .offline) }
            guard let l = j["items"] as? [Any] else { return done(.foreign) } // someone else's playlist comes without its songs
            let rows = l.compactMap { x -> Info? in let x = x as? Info; return (p[1] == "playlist" ? x?["item"] as? Info ?? x?["track"] as? Info : x).flatMap(Playlists.item) }
            done(.rows(rows, total: j["total"] as? Int ?? rows.count, next: l.isEmpty || j["next"] as? String == nil ? nil : from + l.count))
        }
    }
    /// Plays the track and carries on through its playlist or album.
    func play(_ uri: String, in context: String, _ done: @escaping (Bool) -> Void) { call("/me/player/play", put: ["context_uri": context, "offset": ["uri": uri]]) { c, _ in done((200..<300).contains(c)) } }
    /// nil: Spotify didn't respond.
    func search(_ q: String, kinds: [String] = ["track", "artist", "album", "playlist"], _ done: @escaping ([Info]?) -> Void) {
        call("/search", ["q": q, "type": kinds.joined(separator: ","), "limit": "5"]) { code, j in
            done(code != 200 ? nil : kinds.flatMap { ((j?[$0 + "s"] as? Info)?["items"] as? [Any] ?? []).compactMap { ($0 as? Info).flatMap(Playlists.item) } })
        }
    }
}
