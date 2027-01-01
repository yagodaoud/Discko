//! Everything against a fake local server; the real internet only in the tests marked with `ignore`.
use super::*;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

#[derive(Clone, Debug, Default)]
struct Req {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    auth: String,
    agent: String,
    body: String,
}
impl Req {
    fn q(&self, k: &str) -> &str {
        self.query.iter().find(|p| p.0 == k).map_or("", |p| &p.1)
    }
    fn form(&self, k: &str) -> String {
        pairs(&self.body).into_iter().find(|p| p.0 == k).map(|p| p.1).unwrap_or_default()
    }
}
fn pairs(s: &str) -> Vec<(String, String)> {
    s.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (spotify::decode(k), spotify::decode(v))).collect()
}

struct Res {
    status: u16,
    headers: String,
    body: Vec<u8>,
}
fn ok(v: Value) -> Res {
    Res { status: 200, headers: String::new(), body: v.to_string().into_bytes() }
}
fn code(status: u16) -> Res {
    Res { status, headers: String::new(), body: b"{}".to_vec() }
}

type Handler = dyn Fn(&Req) -> Res + Send + Sync;
struct Server {
    url: String,
    log: Arc<Mutex<Vec<Req>>>,
}
impl Server {
    fn start(handler: impl Fn(&Req) -> Res + Send + Sync + 'static) -> Self {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", door.local_addr().unwrap());
        let log: Arc<Mutex<Vec<Req>>> = Arc::default();
        let (seen, handler): (_, Arc<Handler>) = (log.clone(), Arc::new(handler));
        std::thread::spawn(move || {
            for stream in door.incoming().flatten() {
                let (seen, handler) = (seen.clone(), handler.clone());
                std::thread::spawn(move || serve(stream, &seen, &*handler));
            }
        });
        Self { url, log }
    }
    fn count(&self, method: &str, path: &str) -> usize {
        lock(&self.log).iter().filter(|r| r.method == method && r.path == path).count()
    }
    fn hits(&self, method: &str, path: &str) -> Vec<Req> {
        lock(&self.log).iter().filter(|r| r.method == method && r.path == path).cloned().collect()
    }
}
fn serve(mut s: TcpStream, log: &Mutex<Vec<Req>>, handler: &Handler) {
    let mut got = Vec::new();
    let mut buf = [0; 4096];
    let head_end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match s.read(&mut buf) {
            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
            _ => return,
        }
    };
    let head = String::from_utf8_lossy(&got[..head_end]).into_owned();
    let header = |n: &str| {
        head.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case(n))
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default()
    };
    let length: usize = header("content-length").parse().unwrap_or(0);
    while got.len() < head_end + length {
        match s.read(&mut buf) {
            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
            _ => return,
        }
    }
    let mut first = head.split_whitespace();
    let method = first.next().unwrap_or_default().to_string();
    let target = first.next().unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let req = Req {
        method,
        path: path.into(),
        query: pairs(query),
        auth: header("authorization"),
        agent: header("user-agent"),
        body: String::from_utf8_lossy(&got[head_end..]).into_owned(),
    };
    lock(log).push(req.clone());
    let res = handler(&req);
    let _ = write!(s, "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n", res.status, res.body.len(), res.headers);
    let _ = s.write_all(&res.body);
}

#[derive(Clone, Default)]
struct Mem(Arc<Mutex<Option<String>>>);
impl disk::Vault for Mem {
    fn get(&self) -> Option<String> {
        lock(&self.0).clone()
    }
    fn set(&self, s: &str) -> bool {
        *lock(&self.0) = Some(s.into());
        true
    }
    fn delete(&self) {
        *lock(&self.0) = None;
    }
}

const CLIENT: &str = "0123456789abcdef0123456789abcdef";

fn temp() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("discko-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Env {
    cloud: Cloud,
    server: Server,
    vault: Mem,
    opened: Arc<Mutex<Vec<String>>>,
    dir: PathBuf,
    news: Arc<AtomicUsize>,
}

fn config(url: &str, dir: &std::path::Path, vault: Mem, opened: Arc<Mutex<Vec<String>>>) -> Config {
    Config {
        accounts: url.into(),
        api: format!("{url}/v1"),
        lrclib: url.into(),
        ytm: url.into(),
        itunes: url.into(),
        releases: format!("{url}/latest"),
        port: 0,
        config_dir: dir.into(),
        cache_dir: dir.join("cache"),
        vault: Box::new(vault),
        open: Box::new(move |u| {
            lock(&opened).push(u.into());
            true
        }),
        https_only: false,
        fake: false,
        gap: Duration::from_millis(20),
        check: Duration::from_millis(80),
        debounce: Duration::from_millis(100),
        settle: Duration::from_millis(10),
        retry: Duration::from_millis(50),
        again: Duration::from_millis(400),
    }
}

/// `on`: has signed in before (there is a stored key).
fn env(on: bool, handler: impl Fn(&Req) -> Res + Send + Sync + 'static) -> Env {
    let tokens = AtomicUsize::new(0);
    let server = Server::start(move |r| {
        if r.path == "/api/token" {
            let n = tokens.fetch_add(1, Ordering::SeqCst) + 1;
            let special = handler(r);
            if special.status != 599 {
                return special;
            }
            std::thread::sleep(Duration::from_millis(60));
            return ok(json!({"access_token": format!("a{n}"), "expires_in": 3600, "refresh_token": format!("r{n}"),
                "scope": spotify::SCOPES}));
        }
        handler(r)
    });
    let (vault, dir, opened) = (Mem::default(), temp(), Arc::<Mutex<Vec<String>>>::default());
    if on {
        std::fs::write(dir.join("prefs.json"), json!({"conta": "1", "clientID": CLIENT, "escopo": spotify::SCOPES}).to_string()).unwrap();
        disk::Vault::set(&vault, "r0");
    }
    let news = Arc::new(AtomicUsize::new(0));
    let n = news.clone();
    let cloud = Cloud::with(
        config(&server.url, &dir, vault.clone(), opened.clone()),
        Arc::new(move || {
            n.fetch_add(1, Ordering::SeqCst);
        }),
    );
    Env { cloud, server, vault, opened, dir, news }
}
/// Default token answer (`env` fills it in).
fn pass() -> Res {
    code(599)
}

fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(8), "demorou demais: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn ready<T>(what: &str, mut f: impl FnMut() -> Load<T>) -> T {
    wait(what, || match f() {
        Load::Ready(v) => Some(v),
        Load::Failed(e) => panic!("{what}: {e}"),
        Load::Loading => None,
    })
}
fn failed<T>(what: &str, mut f: impl FnMut() -> Load<T>) -> String {
    wait(what, || match f() {
        Load::Failed(e) => Some(e),
        _ => None,
    })
}
fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn song(i: usize) -> Value {
    json!({"uri": format!("spotify:track:t{i}"), "name": format!("Música {i}"), "duration_ms": 200000,
        "artists": [{"name": "Fulana"}, {"name": "Beltrano"}],
        "album": {"name": format!("Álbum {}", i / 10), "images": [
            {"url": "https://exemplo.invalid/640", "width": 640}, {"url": "https://exemplo.invalid/300", "width": 300},
            {"url": "https://exemplo.invalid/64", "width": 64}]}})
}
fn queue_of(current: usize, next: &[usize]) -> Value {
    json!({"currently_playing": song(current), "queue": next.iter().map(|&i| song(i)).collect::<Vec<_>>()})
}

// MARK: sign in

/// Plays the browser's part: requests the callback address.
fn visit(base: &str, path: &str) -> (u16, String) {
    let res = agent(false).get(format!("{base}{path}")).call().unwrap();
    let status = res.status().as_u16();
    (status, res.into_body().read_to_string().unwrap())
}
/// (callback address without the path, parameters of the authorization request)
fn authorize(e: &Env) -> (String, Vec<(String, String)>) {
    let url = wait("open the browser", || lock(&e.opened).pop());
    let q = pairs(url.split_once('?').unwrap().1);
    let back = q.iter().find(|p| p.0 == "redirect_uri").unwrap().1.clone();
    (back.strip_suffix("/login").unwrap().into(), q)
}
fn get<'a>(q: &'a [(String, String)], k: &str) -> &'a str {
    &q.iter().find(|p| p.0 == k).unwrap().1
}

#[test]
fn full_login() {
    let e = env(false, |r| match r.path.as_str() {
        "/api/token" => pass(),
        "/v1/me/player/queue" => ok(queue_of(0, &[1, 2])),
        _ => code(404),
    });
    assert_eq!(e.cloud.login(), Login::Off);
    assert_eq!(e.cloud.queue(), Load::Failed("Conecte sua conta do Spotify.".into()));
    assert_eq!(e.cloud.redirect(), "http://127.0.0.1:8989/login");
    e.cloud.connect(&format!(" {CLIENT} "));
    assert_eq!(e.cloud.login(), Login::Waiting);
    let (back, q) = authorize(&e);
    assert_eq!(get(&q, "client_id"), CLIENT);
    assert_eq!(get(&q, "response_type"), "code");
    assert_eq!(get(&q, "code_challenge_method"), "S256");
    assert_eq!(get(&q, "scope"), "user-read-playback-state user-modify-playback-state playlist-read-private playlist-read-collaborative");

    // wrong state: 404 and keeps waiting
    assert_eq!(visit(&back, "/login?code=xx&state=wrong").0, 404);
    assert_eq!(visit(&back, "/favicon.ico").0, 404);
    assert_eq!(visit(&back, "/login?code=xx").0, 404);
    assert_eq!(e.server.count("POST", "/api/token"), 0);
    assert_eq!(e.cloud.login(), Login::Waiting);

    let (status, page) = visit(&back, &format!("/login?code=o+c%C3%B3digo&state={}", get(&q, "state")));
    assert_eq!(status, 200);
    assert!(page.contains("Pode voltar pro Discko") && page.contains("Conectado!"), "{page}");
    wait("ligar", || (e.cloud.login() == Login::On).then_some(()));
    let t = &e.server.hits("POST", "/api/token")[0];
    assert_eq!(t.form("grant_type"), "authorization_code");
    assert_eq!(t.form("code"), "o código");
    assert_eq!(t.form("redirect_uri"), format!("{back}/login"));
    assert_eq!(t.agent, "Discko");
    // the challenge sent is the verifier's
    use sha2::Digest;
    assert_eq!(get(&q, "code_challenge"), spotify::base64url(&sha2::Sha256::digest(t.form("code_verifier").as_bytes())));
    assert_eq!(disk::Vault::get(&e.vault).as_deref(), Some("r1"));

    let rows = ready("fila", || e.cloud.queue());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].subtitle, "Fulana, Beltrano");
    assert_eq!(rows[0].art, Art::Url("https://exemplo.invalid/300".into()));
    assert_eq!(e.server.hits("GET", "/v1/me/player/queue")[0].auth, "Bearer a1");
    assert!(e.news.load(Ordering::SeqCst) > 0);

    // preferences don't store tokens
    drop(e.cloud);
    let prefs = std::fs::read_to_string(e.dir.join("prefs.json")).unwrap();
    assert!(prefs.contains("\"conta\"") && !prefs.contains("a1") && !prefs.contains("r1"), "{prefs}");
}

#[test]
fn login_refusals() {
    let e = env(false, |r| match r.path.as_str() {
        "/api/token" => Res { status: 400, headers: String::new(), body: br#"{"error":"invalid_client"}"#.to_vec() },
        _ => code(404),
    });
    e.cloud.connect("curto");
    assert!(matches!(e.cloud.login(), Login::Failed(t) if t.contains("32 letras")));
    assert!(lock(&e.opened).is_empty());

    e.cloud.connect(CLIENT);
    let (back, q) = authorize(&e);
    let (status, page) = visit(&back, &format!("/login?error=access_denied&state={}", get(&q, "state")));
    assert!(status == 200 && page.contains("Nada foi conectado"));
    wait("recusa", || matches!(e.cloud.login(), Login::Failed(t) if t.starts_with("Você não autorizou")).then_some(()));

    e.cloud.connect(CLIENT);
    let (back, q) = authorize(&e);
    let (_, page) = visit(&back, &format!("/login?code=x&state={}", get(&q, "state")));
    assert!(page.contains("Não deu certo"));
    wait("token refusal", || matches!(e.cloud.login(), Login::Failed(t) if t.contains("Confira o Client ID")).then_some(()));
    assert_eq!(disk::Vault::get(&e.vault), None);

    // canceling releases the port
    e.cloud.connect(CLIENT);
    let (back, _) = authorize(&e);
    e.cloud.disconnect();
    assert_eq!(e.cloud.login(), Login::Off);
    wait("porta solta", || TcpStream::connect(back.strip_prefix("http://").unwrap()).is_err().then_some(()));
}

#[test]
fn one_renewal_at_a_time_and_401() {
    static REFUSE: AtomicUsize = AtomicUsize::new(0);
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => pass(),
        "/v1/me/player/queue" if REFUSE.load(Ordering::SeqCst) == 1 && r.auth == "Bearer a1" => code(401),
        "/v1/me/player/queue" if REFUSE.load(Ordering::SeqCst) == 2 => code(401),
        "/v1/me/player/queue" => ok(queue_of(0, &[1])),
        "/v1/me/playlists" => ok(json!({"items": [], "next": null})),
        "/v1/search" => ok(json!({})),
        _ => code(404),
    });
    assert_eq!(e.cloud.login(), Login::On);
    // three requests at once, without an access token: a single refresh
    let c = &e.cloud;
    let _ = (c.queue(), c.playlists(), c.search("x"));
    ready("fila", || c.queue());
    ready("playlists", || c.playlists());
    ready("busca", || c.search("x"));
    assert_eq!(e.server.count("POST", "/api/token"), 1);
    let t = &e.server.hits("POST", "/api/token")[0];
    assert_eq!((t.form("grant_type").as_str(), t.form("refresh_token").as_str(), t.form("client_id").as_str()), ("refresh_token", "r0", CLIENT));
    assert_eq!(disk::Vault::get(&e.vault).as_deref(), Some("r1"), "the new key is stored");

    // 401: refreshes once and repeats
    REFUSE.store(1, Ordering::SeqCst);
    let before = e.server.count("GET", "/v1/me/player/queue");
    c.refresh_queue();
    wait("renovar", || (e.server.count("GET", "/v1/me/player/queue") >= before + 2).then_some(()));
    sleep(100);
    assert_eq!(e.server.count("POST", "/api/token"), 2);
    assert_eq!(e.server.hits("GET", "/v1/me/player/queue").last().unwrap().auth, "Bearer a2");

    // always 401: doesn't loop
    REFUSE.store(2, Ordering::SeqCst);
    let before = e.server.count("GET", "/v1/me/player/queue");
    c.refresh_queue();
    sleep(600);
    assert_eq!(e.server.count("GET", "/v1/me/player/queue"), before + 2);
    assert!(matches!(c.queue(), Load::Ready(_)), "what was there stays on screen");
}

#[test]
fn expired_authorization_logs_out() {
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => Res { status: 400, headers: String::new(), body: br#"{"error":"invalid_grant"}"#.to_vec() },
        _ => code(500),
    });
    let _ = e.cloud.queue();
    wait("desligar", || matches!(e.cloud.login(), Login::Failed(t) if t == "A autorização venceu. Conecte de novo.").then_some(()));
    wait("apagar a chave", || disk::Vault::get(&e.vault).is_none().then_some(()));
    assert_eq!(e.cloud.pref("conta").as_deref(), Some("0"));
    assert!(matches!(e.cloud.playlists(), Load::Failed(_)));
}

#[test]
fn pause_on_429_and_messages() {
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => pass(),
        "/v1/search" => Res { status: 429, headers: "Retry-After: 45\r\n".into(), body: vec![] },
        _ => code(403),
    });
    assert!(failed("429", || e.cloud.search("a")).contains("pausa"));
    let pause = lock(&e.cloud.0.spot).pause.unwrap().saturating_duration_since(Instant::now());
    assert!(pause > Duration::from_secs(40) && pause <= Duration::from_secs(45), "{pause:?}");
    // during the pause nothing goes to the internet
    let before = lock(&e.server.log).len();
    assert!(failed("fila", || e.cloud.queue()).contains("pausa"));
    assert!(failed("playlists", || e.cloud.playlists()).contains("pausa"));
    e.cloud.enqueue("spotify:track:t1");
    assert!(wait("aviso", || e.cloud.notice()).contains("pausa"));
    assert_eq!(lock(&e.server.log).len(), before);

    lock(&e.cloud.0.spot).pause = None;
    sleep(450);
    wait("403", || matches!(e.cloud.playlists(), Load::Failed(t) if t.contains("liberada")).then_some(()));
    e.cloud.enqueue("spotify:track:t1");
    assert!(wait("aviso", || e.cloud.notice()).contains("Premium"));
    assert_eq!(e.cloud.notice(), None);
}

#[test]
fn pages() {
    let e = env(true, |r| {
        let (limit, offset): (usize, usize) = (r.q("limit").parse().unwrap_or(0), r.q("offset").parse().unwrap_or(0));
        let page = |total: usize, f: &dyn Fn(usize) -> Value| {
            let items: Vec<Value> = (offset..(offset + limit).min(total)).map(f).collect();
            ok(json!({"items": items, "total": total, "next": (offset + limit < total).then_some("mais")}))
        };
        match r.path.as_str() {
            "/api/token" => pass(),
            "/v1/playlists/grande/items" => page(450, &|i| json!({"item": song(i)})),
            "/v1/playlists/velha/items" => page(3, &|i| if i == 1 { json!({"track": null}) } else { json!({"track": song(i)}) }),
            "/v1/playlists/alheia/items" => code(403),
            "/v1/playlists/oca/items" => ok(json!({"total": 9})),
            "/v1/albums/disco/tracks" => page(60, &|i| {
                let mut s = song(i);
                s.as_object_mut().unwrap().remove("album");
                s
            }),
            "/v1/artists/alguem/albums" => page(14, &|i| json!({"uri": format!("spotify:album:a{i}"), "name": format!("Disco {i}"), "artists": [{"name": "Fulana"}]})),
            "/v1/me/playlists" => page(70, &|i| json!({"uri": format!("spotify:playlist:p{i}"), "name": format!("Lista {i}"), "items": {"total": i}, "images": [{"url": "https://exemplo.invalid/p", "width": null}]})),
            _ => code(404),
        }
    });
    let c = &e.cloud;
    let big = wait("300", || match c.tracks("spotify:playlist:grande") {
        Load::Ready(v) if v.len() == 300 => Some(v),
        Load::Failed(t) => panic!("{t}"),
        _ => None,
    });
    assert_eq!(big[299].uri, "spotify:track:t299");
    sleep(100);
    let offsets: Vec<String> = e.server.hits("GET", "/v1/playlists/grande/items").iter().map(|r| format!("{}/{}", r.q("offset"), r.q("limit"))).collect();
    assert_eq!(offsets, ["0/100", "100/100", "200/100"]);

    assert_eq!(ready("faixa antiga", || c.tracks("spotify:playlist:velha")).len(), 2);
    let disco = wait("album", || match c.tracks("spotify:album:disco") {
        Load::Ready(v) if v.len() == 60 => Some(v),
        _ => None,
    });
    assert_eq!(disco[0].kind, Kind::Track);
    let albums = wait("artista", || match c.tracks("spotify:artist:alguem") {
        Load::Ready(v) if v.len() == 14 => Some(v),
        _ => None,
    });
    assert_eq!((albums[0].kind, albums[0].subtitle.as_str()), (Kind::Album, "Álbum · Fulana"));
    let lists = wait("playlists", || match c.playlists() {
        Load::Ready(v) if v.len() == 70 => Some(v),
        _ => None,
    });
    assert_eq!(lists[0].subtitle, "");
    assert_eq!(lists[1].subtitle, "1 música");
    assert_eq!(lists[2].subtitle, "2 músicas");
    assert_eq!(lists[2].art, Art::Url("https://exemplo.invalid/p".into()));
    assert!(failed("403", || c.tracks("spotify:playlist:alheia")).contains("não deixa ver"));
    assert!(failed("sem itens", || c.tracks("spotify:playlist:oca")).contains("não deixa ver"));
    assert!(failed("404", || c.tracks("spotify:album:sumiu")).contains("Não achei"));
    assert!(failed("endereço", || c.tracks("spotify:user:x:collection")).contains("Não dá"));
    // asking again doesn't hit the internet (nor does the one that failed, for a while)
    let _ = failed("403 de novo", || c.tracks("spotify:playlist:alheia"));
    sleep(450);
    let _ = c.tracks("spotify:playlist:alheia");
    sleep(100);
    let before = lock(&e.server.log).len();
    for _ in 0..50 {
        let _ = (c.tracks("spotify:playlist:grande"), c.playlists(), c.tracks("spotify:playlist:alheia"));
    }
    sleep(50);
    assert_eq!(lock(&e.server.log).len(), before);
}

#[test]
fn search_out_of_order() {
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => pass(),
        "/v1/search" => {
            let q = r.q("q").to_string();
            if q == "lenta" {
                sleep(500);
            }
            ok(json!({"tracks": {"items": [{"uri": format!("spotify:track:x{}", q.len()), "name": q}]},
                "playlists": {"items": [null, {"uri": "spotify:playlist:p", "name": "Lista", "tracks": {"total": 2}}]},
                "artists": {"items": [{"uri": "spotify:artist:a", "name": "Alguém"}]}, "albums": {"items": []}}))
        }
        _ => code(404),
    });
    let c = &e.cloud;
    assert_eq!(c.search("  "), Load::Ready(vec![]));
    // typing fast: only the last one goes
    for q in ["r", "ro", "rock & roll + 1"] {
        assert_eq!(c.search(q), Load::Loading);
        sleep(20);
    }
    let rows = ready("busca", || c.search("rock & roll + 1"));
    assert_eq!(e.server.count("GET", "/v1/search"), 1);
    let r = &e.server.hits("GET", "/v1/search")[0];
    assert_eq!((r.q("q"), r.q("type"), r.q("limit")), ("rock & roll + 1", "track,artist,album,playlist", "5"));
    assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), [Kind::Track, Kind::Artist, Kind::Playlist]);

    // the old answer arrives later and doesn't take the new one's place
    let _ = c.search("lenta");
    wait("pedido lento", || (e.server.count("GET", "/v1/search") == 2).then_some(()));
    let _ = c.search("nova");
    assert_eq!(ready("nova", || c.search("nova"))[0].title, "nova");
    sleep(600);
    assert_eq!(ready("continua", || c.search("nova"))[0].title, "nova");
    assert_eq!(e.server.count("GET", "/v1/search"), 3);
}

#[test]
fn queue_waits_for_spotify() {
    static N: AtomicUsize = AtomicUsize::new(0);
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => pass(),
        // the first two answers still talk about the previous song
        "/v1/me/player/queue" => match N.fetch_add(1, Ordering::SeqCst) {
            0 => ok(queue_of(0, &[1, 2])),
            1 | 2 => ok(queue_of(0, &[1, 2])),
            _ => ok(queue_of(1, &[2, 3])),
        },
        _ => code(404),
    });
    let c = &e.cloud;
    assert_eq!(ready("fila", || c.queue())[0].title, "Música 1");
    c.note(&playing(1));
    c.refresh_queue();
    wait("new queue", || (ready("fila", || c.queue())[0].title == "Música 2").then_some(()));
    assert_eq!(N.load(Ordering::SeqCst), 4);
}

fn playing(i: usize) -> Playback {
    Playback {
        track: Some(Track { key: format!("spotify:track:t{i}"), title: format!("Música {i}"), artist: "Fulana".into(), album: format!("Álbum {i}"), art: Art::Url("https://exemplo.invalid/a".into()), duration_ms: 200000 }),
        playing: true,
        ..Default::default()
    }
}

/// A fake Spotify that really moves through the queue.
fn player(shuffle: bool, lose: usize) -> (Env, Arc<AtomicUsize>) {
    let at = Arc::new(AtomicUsize::new(0));
    let (a, calls) = (at.clone(), AtomicUsize::new(0));
    let e = env(true, move |r| match (r.method.as_str(), r.path.as_str()) {
        (_, "/api/token") => pass(),
        (_, "/v1/me/player/queue") => {
            let now = a.load(Ordering::SeqCst);
            ok(queue_of(now, &(now + 1..now + 9).collect::<Vec<_>>()))
        }
        (_, "/v1/me/player") => ok(json!({"context": {"uri": "spotify:playlist:abc"}, "shuffle_state": shuffle, "item": song(a.load(Ordering::SeqCst))})),
        (_, "/v1/playlists/abc/items") => ok(json!({"items": (0..30).map(|i| json!({"item": song(i)})).collect::<Vec<_>>(), "next": null})),
        ("PUT", "/v1/me/player/play") => {
            let j: Value = serde_json::from_str(&r.body).unwrap();
            let uri = j["offset"]["uri"].as_str().unwrap_or_default();
            a.store(uri.trim_start_matches("spotify:track:t").parse().unwrap_or(0), Ordering::SeqCst);
            code(204)
        }
        ("POST", "/v1/me/player/next") => {
            // the app loses skip number `lose`
            if calls.fetch_add(1, Ordering::SeqCst) + 1 != lose {
                a.fetch_add(1, Ordering::SeqCst);
            }
            code(204)
        }
        _ => code(404),
    });
    (e, at)
}
fn jump(e: &Env, n: usize) {
    assert!(ready("fila", || e.cloud.queue()).len() > n);
    e.cloud.play_from_queue(n);
    assert_eq!(e.cloud.jumping().unwrap().title, format!("Música {}", n + 1));
    wait("chegar", || e.cloud.jumping().is_none().then_some(()));
}

#[test]
fn queue_direct() {
    let (e, at) = player(false, 0);
    jump(&e, 4);
    assert_eq!(at.load(Ordering::SeqCst), 5);
    assert_eq!(e.server.count("POST", "/v1/me/player/next"), 0);
    let put = &e.server.hits("PUT", "/v1/me/player/play")[0];
    assert_eq!(serde_json::from_str::<Value>(&put.body).unwrap(), json!({"context_uri": "spotify:playlist:abc", "offset": {"uri": "spotify:track:t5"}}));
    wait("queue afterwards", || (ready("fila", || e.cloud.queue())[0].title == "Música 6").then_some(()));
}

#[test]
fn queue_step_by_step() {
    let (e, at) = player(true, 0);
    jump(&e, 4);
    assert_eq!(at.load(Ordering::SeqCst), 5);
    assert_eq!(e.server.count("POST", "/v1/me/player/next"), 5);
    assert_eq!(e.server.count("PUT", "/v1/me/player/play"), 0);
}

#[test]
fn queue_makes_up_for_a_lost_skip() {
    let (e, at) = player(true, 3);
    jump(&e, 4);
    assert_eq!(at.load(Ordering::SeqCst), 5);
    assert_eq!(e.server.count("POST", "/v1/me/player/next"), 6);
}

#[test]
fn queue_next_and_click_in_the_middle() {
    let (e, at) = player(true, 0);
    jump(&e, 0);
    assert_eq!(e.server.count("POST", "/v1/me/player/next"), 1);
    assert_eq!(e.server.count("GET", "/v1/me/player"), 0, "a single one needs no look at the list");
    wait("queue afterwards", || (ready("fila", || e.cloud.queue())[0].title == "Música 2").then_some(()));
    // another choice while moving: goes on to the new one, and the ones in between don't enter the recents
    e.cloud.play_from_queue(2);
    e.cloud.play_from_queue(1);
    e.cloud.note(&playing(2));
    assert!(e.cloud.recents().is_empty());
    wait("chegar", || e.cloud.jumping().is_none().then_some(()));
    assert_eq!(at.load(Ordering::SeqCst), 6);
    e.cloud.note(&playing(6));
    assert_eq!(e.cloud.recents().len(), 1);
}

#[test]
fn play_and_enqueue() {
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => pass(),
        "/v1/me/player/play" if r.body.contains("ruim") => code(404),
        "/v1/me/player/play" => code(204),
        "/v1/me/player/queue" if r.method == "POST" => code(204),
        "/v1/me/player/queue" => ok(queue_of(0, &[1])),
        _ => code(404),
    });
    let c = &e.cloud;
    let sent = |n: usize| -> Value {
        wait("play", || e.server.hits("PUT", "/v1/me/player/play").get(n).map(|r| serde_json::from_str(&r.body).unwrap()))
    };
    c.play("spotify:track:a", "spotify:album:b");
    assert_eq!(sent(0), json!({"context_uri": "spotify:album:b", "offset": {"uri": "spotify:track:a"}}));
    c.play("spotify:track:a", "");
    assert_eq!(sent(1), json!({"uris": ["spotify:track:a"]}));
    c.play("spotify:playlist:p", "");
    assert_eq!(sent(2), json!({"context_uri": "spotify:playlist:p"}));
    c.play("spotify:track:a", "spotify:playlist:ruim");
    assert_eq!(sent(4), json!({"uris": ["spotify:track:a"]}), "the list was not accepted: plays just the song");
    c.enqueue("spotify:track:z");
    let q = wait("enfileirar", || e.server.hits("POST", "/v1/me/player/queue").first().cloned());
    assert_eq!(q.q("uri"), "spotify:track:z");
    assert_eq!(c.notice(), None);
    c.play("spotify:track:ruim", "");
    assert!(wait("aviso", || c.notice()).contains("Abra o Spotify"));
}

// MARK: lyrics

const LRC: &str = "[00:01.00] um\n[00:05.50][00:20.00] <00:05.50> dois\n[00:09.00]\n[00:12.00] três\n[ar: ninguém]";
fn rec(duration: f64, text: &str) -> Value {
    json!({"duration": duration, "syncedLyrics": format!("[00:01.00] {text}\n[00:02.00] b\n[00:03.00] c")})
}

#[test]
fn lyrics_parse_and_clean() {
    let v = lyrics::parse(LRC);
    assert_eq!(v.iter().map(|v| (v.at_ms, v.text.as_str())).collect::<Vec<_>>(), [(1000, "um"), (5500, "dois"), (9000, ""), (12000, "três"), (20000, "dois")]);
    assert_eq!(lyrics::parse("[0:07] a <3 b")[0].text, "a <3 b");
    for (from, to) in [
        ("Música - Remastered 2011", "Música"),
        ("Música - 2011 Remaster", "Música"),
        ("Música (feat. Fulano)", "Música"),
        ("Música [From \"Filme\"] - Radio Edit", "Música"),
        ("Música - Ao Vivo - Live", "Música - Ao Vivo"),
        ("Música - Fulano Remix", "Música"),
        ("Coração (Deluxe) (With Ciclana)", "Coração"),
        ("Alive (Livery)", "Alive (Livery)"),
        ("Anti-Hero", "Anti-Hero"),
        ("Uma - Outra", "Uma - Outra"),
        ("(Live)", "(Live)"),
        ("Ação - É ISSO - Versão", "Ação - É ISSO - Versão"),
    ] {
        assert_eq!(lyrics::plain(from), to, "{from}");
    }
}

#[test]
fn lyrics_choice() {
    let rows = [rec(188.0, "longe"), rec(201.0, "um segundo"), rec(202.5, "dois"), json!({"duration": 200.0, "syncedLyrics": null}), json!({"duration": 200.0, "syncedLyrics": "[00:01.00] só uma"})];
    assert_eq!(lyrics::best(&rows, 200.0, false)[0].text, "um segundo");
    assert!(lyrics::best(&rows, 230.0, false).is_empty());
    // DJ: plays 90 s of a 200 s song; the most common duration counts
    let rows = [rec(120.0, "curta"), rec(130.0, "certa"), rec(130.2, "certa"), rec(149.0, "outra"), rec(200.0, "longe demais")];
    assert!(lyrics::best(&rows, 90.0, false).is_empty());
    assert_eq!(lyrics::best(&rows, 90.0, true)[0].text, "certa");
}

fn track(title: &str, artist: &str, ms: u64) -> Track {
    Track { key: title.into(), title: title.into(), artist: artist.into(), duration_ms: ms, ..Default::default() }
}

#[test]
fn lyrics_over_the_network() {
    let e = env(false, |r| match (r.q("track_name"), r.q("artist_name")) {
        ("Canção + Mais", "Ana, Bia") => ok(json!([])),
        ("Canção + Mais", "Ana") => ok(json!([rec(150.0, "da Ana")])),
        ("Curtida", "DJ") => ok(json!([rec(200.0, "inteira")])),
        ("Quebrada", _) => code(503),
        _ => ok(json!([])),
    });
    let c = &e.cloud;
    let t = track("Canção + Mais - Remastered", "Ana, Bia", 151_000);
    assert_eq!(c.lyrics(&t), Load::Loading);
    assert_eq!(ready("letra", || c.lyrics(&t))[0].text, "da Ana");
    assert_eq!(e.server.count("GET", "/api/search"), 2);
    assert!(e.server.hits("GET", "/api/search").iter().all(|r| r.agent == "Discko" && r.query.len() == 2 && r.auth.is_empty()));
    let none = track("Sem letra", "Ninguém", 100_000);
    assert!(ready("sem letra", || c.lyrics(&none)).is_empty());
    assert!(ready("sem duração", || c.lyrics(&track("x", "y", 0))).is_empty());
    // the app reports the DJ: a shortened track uses the full recording
    assert!(ready("sem dj", || c.lyrics(&track("Curtida", "DJ", 160_000))).is_empty());
    c.set_dj(true);
    let _ = std::fs::remove_dir_all(e.dir.join("cache"));
    assert_eq!(ready("dj", || c.lyrics(&track("Curtida", "DJ", 160_000)))[0].text, "inteira");
    c.set_dj(false);
    // bad network: a message, without insisting; after a while it tries again
    let bad = track("Quebrada", "Z", 100_000);
    assert_eq!(failed("falha", || c.lyrics(&bad)), "Não consegui buscar a letra.");
    let before = e.server.count("GET", "/api/search");
    for _ in 0..20 {
        let _ = c.lyrics(&bad);
    }
    sleep(50);
    assert_eq!(e.server.count("GET", "/api/search"), before);
    sleep(400);
    let _ = c.lyrics(&bad);
    wait("again", || (e.server.count("GET", "/api/search") == before + 1).then_some(()));
    // the lyrics (and the lack of them) stay on disk
    let empty = track("Outra sem letra", "Ninguém", 100_000);
    assert!(ready("sem letra", || c.lyrics(&empty)).is_empty());
    let again = Cloud::with(config(&e.server.url, &e.dir, Mem::default(), Arc::default()), Arc::new(|| {}));
    let before = e.server.count("GET", "/api/search");
    assert!(ready("missing, from disk", || again.lyrics(&empty)).is_empty());
    again.set_dj(true);
    assert_eq!(ready("letra do disco", || again.lyrics(&track("Curtida", "DJ", 160_000)))[0].text, "inteira");
    assert_eq!(e.server.count("GET", "/api/search"), before);
}

#[test]
fn dj_lyrics_found_through_the_account() {
    let e = env(true, |r| match r.path.as_str() {
        "/api/token" => pass(),
        "/v1/me/player" => ok(json!({"context": {"uri": library::DJ}})),
        "/api/search" => ok(json!([rec(200.0, "inteira")])),
        _ => code(404),
    });
    assert_eq!(ready("dj", || e.cloud.lyrics(&track("Curtida", "DJ", 160_000)))[0].text, "inteira");
}

// MARK: covers

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8, y as u8, 80, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn covers() {
    let e = env(false, |r| match r.path.as_str() {
        "/boa" => Res { status: 200, headers: String::new(), body: png(640, 320) },
        "/quebrada" => Res { status: 200, headers: String::new(), body: b"this is not an image".to_vec() },
        _ => code(404),
    });
    let c = &e.cloud;
    let url = |p: &str| Art::Url(format!("{}{p}", e.server.url));
    assert!(c.cover(&Art::None, 100).is_none());
    let img = wait("cover", || c.cover(&url("/boa"), 100));
    assert_eq!(img.dimensions(), (100, 50));
    assert_eq!(wait("grande", || c.cover(&url("/boa"), 2000)).dimensions(), (640, 320));
    assert_eq!(e.server.count("GET", "/boa"), 1, "the compressed one is kept");
    for p in ["/quebrada", "/sumida"] {
        for _ in 0..100 {
            assert!(c.cover(&url(p), 64).is_none());
            sleep(2);
        }
        assert_eq!(e.server.count("GET", p), 1, "a failure does not keep asking");
    }
    let bytes = Art::Bytes(png(50, 200).into());
    assert_eq!(wait("bytes", || c.cover(&bytes, 100)).dimensions(), (25, 100));
    assert!(Arc::ptr_eq(&c.cover(&bytes, 100).unwrap(), &c.cover(&bytes, 100).unwrap()));
    let file = e.dir.join("capa.png");
    std::fs::write(&file, png(300, 300)).unwrap();
    let art = Art::File(file.clone());
    assert_eq!(wait("file", || c.cover(&art, 64)).dimensions(), (64, 64));
    // the player rewrote the file
    sleep(20);
    std::fs::write(&file, png(100, 50)).unwrap();
    let mut p = playing(1);
    p.track.as_mut().unwrap().art = art.clone();
    c.note(&p);
    wait("new file", || c.cover(&art, 64).filter(|i| i.dimensions() == (64, 32)));
    assert!(c.cover(&Art::File(e.dir.join("nao-existe")), 64).is_none());
    // copy on disk: another launch doesn't download again
    let again = Cloud::with(config(&e.server.url, &e.dir, Mem::default(), Arc::default()), Arc::new(|| {}));
    wait("from disk", || again.cover(&url("/boa"), 100));
    assert_eq!(e.server.count("GET", "/boa"), 1);
}

#[test]
fn cover_is_looked_up() {
    let col = |t: &str| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": t}]}}});
    let row = |name: &str, under: &str, url: &str| json!({"musicResponsiveListItemRenderer": {
        "flexColumns": [col(name), col(under)],
        "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://x/1"}, {"url": url}]}}}}});
    let page = json!({"a": [row("Outra", "Ana", "https://x/errada"), row("Canção", "Vídeo • Ana", "https://i.ytimg.com/v"),
        row("Canção", "Song • Ana • 3:00", "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj")]});
    assert_eq!(search::in_youtube(&page, "canção", "Ana").as_deref(), Some("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"));
    assert_eq!(search::in_youtube(&page, "Canção", "Bia"), None);
    assert_eq!(search::in_youtube(&page, "Canção", ""), None);
    let shop = json!({"results": [{"artistName": "Ana", "artworkUrl100": "https://x/100x100bb.jpg"}]});
    assert_eq!(search::in_itunes(&shop, "Ana").as_deref(), Some("https://x/640x640bb.jpg"));
    assert_eq!(search::in_itunes(&shop, "Bia"), None);

    // not found: doesn't insist; bad network: tries again later
    let e = env(false, |r| match r.path.as_str() {
        "/search" if r.q("term").contains("ruim") => code(503),
        "/youtubei/v1/search" if r.body.contains("ruim") => code(503),
        _ => ok(json!({"results": []})),
    });
    let (lost, bad) = (track("nada", "Ana", 0), track("ruim", "Ana", 0));
    for _ in 0..50 {
        assert!(e.cloud.web_cover(&lost, 100).is_none() && e.cloud.web_cover(&bad, 100).is_none());
        sleep(4);
    }
    assert_eq!(e.server.count("POST", "/youtubei/v1/search"), 2);
    sleep(400);
    let _ = (e.cloud.web_cover(&lost, 100), e.cloud.web_cover(&bad, 100));
    wait("again", || (e.server.count("POST", "/youtubei/v1/search") == 3).then_some(()));
    assert!(e.server.hits("POST", "/youtubei/v1/search").iter().all(|r| r.auth.is_empty()));
}

#[test]
fn only_https_outside_tests() {
    let server = Server::start(|_| ok(json!({})));
    assert!(agent(true).get(&server.url).call().is_err());
    assert_eq!(lock(&server.log).len(), 0);
}

#[test]
fn disk_use_is_capped() {
    let d = temp();
    for i in 0..40 {
        disk::write(&d.join(format!("f{i}")), &[0; 1000]).unwrap();
    }
    disk::prune(&d, 10_000, 1000);
    let left: u64 = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
    assert!(left <= 10_000 && left > 0);
    let mut lru = covers::Lru::<u32, u32>::default_for_test(100);
    for i in 0..10 {
        lru.put(i, i, 30);
    }
    assert_eq!(lru.len(), 3);
    assert_eq!(lru.get(&9), Some(9));
}

// MARK: recents and preferences

#[test]
fn recents_and_preferences() {
    let e = env(false, |_| code(404));
    let c = &e.cloud;
    let art = png(40, 40);
    let with = |i: usize, album: &str, a: Art| {
        let mut p = playing(i);
        let t = p.track.as_mut().unwrap();
        t.album = album.into();
        t.art = a;
        p
    };
    for i in 0..15 {
        c.note(&with(i, &format!("Disco {i}"), Art::Url(format!("https://exemplo.invalid/{i}"))));
    }
    c.note(&with(20, "disco 9", Art::Bytes(art.clone().into()))); // same album: moves up, isn't repeated
    c.note(&with(21, "Sem capa", Art::None));
    c.note(&with(22, "", Art::Url("https://exemplo.invalid/x".into())));
    let file = e.dir.join("tmp-mpris");
    std::fs::write(&file, png(30, 30)).unwrap();
    c.note(&with(23, "Do arquivo", Art::File(file.clone())));
    std::fs::remove_file(&file).unwrap(); // MPRIS deletes the temporary one
    let list = c.recents();
    assert_eq!(list.len(), 12);
    assert_eq!((list[0].album.as_str(), list[1].album.as_str(), list[2].album.as_str()), ("Do arquivo", "disco 9", "Disco 14"));
    assert_eq!(list[0].uri, "spotify:track:t23");
    wait("cover from the file", || c.cover(&list[0].art, 20));
    // the cover arrives after the track (Windows)
    c.note(&with(30, "Atrasada", Art::Url("https://exemplo.invalid/velha".into())));
    c.note(&with(30, "Atrasada", Art::Url("https://exemplo.invalid/nova".into())));
    assert_eq!(c.recents()[0].art, Art::Url("https://exemplo.invalid/nova".into()));
    assert_eq!(c.recents().iter().filter(|r| r.album == "Atrasada").count(), 1);

    assert_eq!(c.pref("tema"), None);
    c.set_pref("tema", "chuva");
    c.set_pref("letra", "com \"aspas\"\ne linha");
    wait("saves on its own", || std::fs::read_to_string(e.dir.join("prefs.json")).ok().filter(|s| s.contains("chuva")));
    c.set_pref("tema", "neon");
    let dir = e.dir.clone();
    drop(e.cloud); // closing writes right away

    let again = Cloud::with(config(&e.server.url, &dir, Mem::default(), Arc::default()), Arc::new(|| {}));
    assert_eq!(again.pref("tema").as_deref(), Some("neon"));
    assert_eq!(again.pref("letra").as_deref(), Some("com \"aspas\"\ne linha"));
    let list = again.recents();
    assert_eq!(list.len(), 12);
    assert_eq!(list[0].album, "Atrasada");
    let saved = list.iter().find(|r| r.album == "disco 9").unwrap();
    assert!(matches!(&saved.art, Art::File(p) if p.exists()));
    wait("saved cover", || again.cover(&saved.art, 20));
    assert_eq!(std::fs::read_dir(dir.join("capas")).unwrap().count(), 2, "no leftovers");
    // a broken file doesn't bring anything down
    std::fs::write(dir.join("prefs.json"), "{{{").unwrap();
    std::fs::write(dir.join("recentes.json"), r#"[{"art":"file:../../segredo"},7]"#).unwrap();
    let broken = Cloud::with(config(&e.server.url, &dir, Mem::default(), Arc::default()), Arc::new(|| {}));
    assert!(broken.recents().is_empty() && broken.pref("tema").is_none());
}

#[test]
fn key_file_is_private_to_the_user() {
    let v = disk::FileVault(temp().join("chave"));
    use disk::Vault;
    assert_eq!(v.get(), None);
    assert!(v.set("TEST-um") && v.set("TEST-dois"));
    assert_eq!(v.get().as_deref(), Some("TEST-dois"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&v.0).unwrap().permissions().mode() & 0o777, 0o600);
    }
    v.delete();
    assert_eq!(v.get(), None);
}

// MARK: fake

#[test]
fn fake_mode() {
    let dir = temp();
    let mut cfg = config("http://127.0.0.1:1", &dir, Mem::default(), Arc::default());
    cfg.fake = true;
    let c = Cloud::with(cfg, Arc::new(|| {}));
    assert_eq!(c.login(), Login::On);
    assert_eq!(c.recents().len(), 8);
    let queue = ready("fila", || c.queue());
    let lists = ready("playlists", || c.playlists());
    assert!(queue.len() > 5 && lists.len() == 6);
    assert!(!ready("faixas", || c.tracks(&lists[0].uri)).is_empty());
    assert!(!ready("álbum", || c.tracks("spotify:album:discko0000000000000002")).is_empty());
    assert!(!ready("busca", || c.search("maré")).is_empty());
    assert!(ready("letra", || c.lyrics(&track("qualquer", "um", 200_000))).len() > 10);
    wait("cover", || c.cover(&queue[0].art, 64));
    wait("cover from an address", || c.cover(&Art::Url("https://exemplo.invalid/z".into()), 64));
    c.play_from_queue(2);
    assert_eq!(ready("fila", || c.queue())[0], queue[3]);
    c.enqueue(&queue[0].uri);
    assert_eq!(ready("fila", || c.queue())[0], queue[0]);
    c.disconnect();
    assert_eq!(c.login(), Login::Off);
    c.connect("");
    assert_eq!(c.login(), Login::Waiting);
    wait("ligar", || (c.login() == Login::On).then_some(()));
    c.note(&playing(1));
    drop(c);
    assert!(!dir.join("recentes.json").exists(), "made-up recents never go to disk");
}

// MARK: for real (run separately: `cargo test -p cloud -- --ignored`)

#[test]
#[ignore = "usa a internet"]
fn lrclib_for_real() {
    let dir = temp();
    let mut cfg = Config::real();
    cfg.config_dir = dir.clone();
    cfg.cache_dir = dir.join("cache");
    cfg.vault = Box::new(Mem::default());
    cfg.fake = false;
    let c = Cloud::with(cfg, Arc::new(|| {}));
    let v = ready("LRCLIB", || c.lyrics(&track("Bohemian Rhapsody - Remastered 2011", "Queen", 354_000)));
    println!("LRCLIB: {} lines; the first at {} ms", v.len(), v.first().map_or(0, |v| v.at_ms));
    assert!(v.len() > 20);
}

/// Stores, reads and deletes a TEST key in the system vault (doesn't touch Discko's).
#[cfg(any(windows, target_os = "linux"))]
#[test]
#[ignore = "uses the system vault"]
fn system_vault() {
    use disk::{SystemVault, Vault};
    let v = SystemVault { service: "Discko-TEST", fallback: None };
    let secret = format!("TEST-{}-{}", std::process::id(), "x".repeat(200));
    let saved = v.set(&secret);
    let read = v.get();
    v.delete();
    println!("vault: stored={saved} read={} deleted={}", read.as_deref() == Some(&secret), v.get().is_none());
    assert!(saved && read == Some(secret) && v.get().is_none());
}
/// No vault on Linux: falls back to the 0600 file.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "depends on the system vault"]
fn vault_or_file() {
    use disk::{FileVault, SystemVault, Vault};
    let path = temp().join("chave");
    let v = SystemVault { service: "Discko-TEST-queda", fallback: Some(FileVault(path.clone())) };
    assert!(v.set("TEST-queda"));
    assert_eq!(v.get().as_deref(), Some("TEST-queda"));
    println!("went to the {}", if path.exists() { "file" } else { "vault" });
    v.delete();
    assert_eq!(v.get(), None);
}

// MARK: new version

fn release(tag: &str, sha: &str) -> impl Fn(&Req) -> Res + Send + Sync + 'static {
    let (tag, sha) = (tag.to_string(), sha.to_string());
    move |r| match r.path.as_str() {
        "/latest" => ok(json!({"tag_name": tag, "assets": [{"name": "novo.bin", "digest": format!("sha256:{sha}"), "browser_download_url": "/novo.bin"}]})),
        "/novo.bin" => Res { status: 200, headers: String::new(), body: b"new program".to_vec() },
        _ => code(404),
    }
}

#[test]
fn compares_versions() {
    for (tag, mine, want) in [("1.0.1", "1.0.0", true), ("v1.10.0", "1.9.9", true), ("2", "1.9.9", true), ("1.0.0", "1.0.0", false), ("1.0", "1.0.0", false), ("0.9.9", "1.0.0", false), ("beta", "1.0.0", false)] {
        assert_eq!(update::newer(tag, mine), want, "{tag} {mine}");
    }
}

#[test]
fn new_version_downloads_only_the_right_file() {
    let sha = "6c9cb9b1a1a0"; // wrong on purpose
    for good in [true, false] {
        let real = {
            use sha2::Digest;
            disk::hex(&sha2::Sha256::digest(b"new program"))
        };
        let e = env(false, release("99.0.0", if good { &real } else { sha }));
        assert_eq!(e.cloud.0.look(), Some(true));
        let res = json!({"tag_name": "99.0.0", "assets": [{"name": "novo.bin", "digest": format!("sha256:{}", if good { &real } else { sha }), "browser_download_url": format!("{}/novo.bin", e.server.url)}]});
        let got = e.cloud.0.fetch(&update::read(&res).unwrap(), "novo.bin", &e.dir.join("versao"));
        assert_eq!(got.is_some(), good);
    }
    let e = env(false, release(env!("CARGO_PKG_VERSION"), sha));
    assert_eq!(e.cloud.0.look(), Some(false));
    assert_eq!(e.cloud.update(), Update::None);
}

#[test]
fn swaps_the_program_in_place() {
    let d = temp();
    let (new, old) = (d.join("n"), d.join("discko.exe"));
    std::fs::write(&new, "novo").unwrap();
    std::fs::write(&old, "velho").unwrap();
    update::swap(&new, &old).unwrap();
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "novo");
    assert!(!d.join("discko.exe.novo").exists());
    assert!(update::swap(&d.join("não existe"), &old).is_none());
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "novo");
}
