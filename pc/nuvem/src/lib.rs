//! Internet e disco: letra, capas, conta do Spotify, recentes e preferências. Nada aqui bloqueia a janela:
//! cada leitura devolve o que já tem e avisa por `Notify` quando chegar o resto.
mod covers;
mod disk;
mod fake;
mod library;
mod lyrics;
mod pool;
mod search;
mod spotify;
mod store;
mod update;
#[cfg(test)]
mod tests;

pub use update::{Update, relaunch};

use base::*;
use pool::{Pool, lock};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Login { #[default] Off, /// Esperando a pessoa autorizar no navegador.
    Waiting, On, Failed(String) }

const REDIRECT: &str = "http://127.0.0.1:8989/login";

/// Endereços, pastas e tempos. Só os testes trocam.
struct Config {
    accounts: String,
    api: String,
    lrclib: String,
    ytm: String,
    itunes: String,
    /// Onde ver qual é a última versão.
    releases: String,
    port: u16,
    config_dir: PathBuf,
    cache_dir: PathBuf,
    vault: Box<dyn disk::Vault>,
    /// Abre o navegador.
    open: Box<dyn Fn(&str) -> bool + Send + Sync>,
    https_only: bool,
    fake: bool,
    /// Espaço entre um pulo e outro na fila.
    gap: Duration,
    /// Quanto esperar para conferir se o pulo chegou.
    check: Duration,
    debounce: Duration,
    /// Depois de trocar de música, a fila demora um pouco para mudar no Spotify.
    settle: Duration,
    retry: Duration,
    /// Quando tentar de novo o que falhou.
    again: Duration,
}

impl Config {
    fn real() -> Self {
        let (config_dir, cache_dir) = disk::dirs();
        Self {
            accounts: "https://accounts.spotify.com".into(),
            api: "https://api.spotify.com/v1".into(),
            lrclib: "https://lrclib.net".into(),
            ytm: "https://music.youtube.com".into(),
            itunes: "https://itunes.apple.com".into(),
            releases: "https://api.github.com/repos/yagodaoud/Discko/releases/latest".into(),
            port: 8989,
            vault: disk::vault(&config_dir),
            config_dir,
            cache_dir,
            open: Box::new(browse),
            https_only: true,
            fake: std::env::var("DISCKO_FAKE").is_ok_and(|v| v == "1"),
            gap: Duration::from_millis(250),
            check: Duration::from_millis(1500),
            debounce: Duration::from_millis(300),
            settle: Duration::from_millis(800),
            retry: Duration::from_millis(2500),
            again: Duration::from_secs(30),
        }
    }
}

fn browse(url: &str) -> bool {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    let child = c.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    child.map(|mut p| {
        std::thread::spawn(move || p.wait());
    })
    .is_ok()
}

struct Inner {
    cfg: Config,
    notify: Notify,
    http: ureq::Agent,
    /// Pedidos à internet, capas e disco: separados, para um não atrasar o outro.
    net: Pool,
    art: Pool,
    disk: Pool,
    store: store::Store,
    covers: Mutex<covers::Covers>,
    lyrics: Mutex<lyrics::Lyrics>,
    search: Mutex<search::Search>,
    spot: Mutex<library::Spot>,
    /// Uma renovação de cada vez.
    renew: Mutex<()>,
    update: Mutex<update::State>,
}

// `ring` compila em qualquer lugar sem cmake; o aviso é só sobre não ter troca de chave pós-quântica
#[allow(deprecated)]
fn agent(https_only: bool) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier) // vale o que o sistema confia (antivírus, proxy da empresa)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    let mut config = ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent("Discko")
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .https_only(https_only)
        .max_redirects(3);
    if !https_only {
        config = config.proxy(None); // testes: o servidor é local
    }
    config.build().new_agent()
}

pub struct Cloud(Arc<Inner>);
impl Cloud {
    pub fn start(notify: Notify) -> Self { Self::with(Config::real(), notify) }

    fn with(cfg: Config, notify: Notify) -> Self {
        let store = store::Store::load(&cfg.config_dir);
        let mut spot = library::Spot::default();
        if cfg.fake {
            store.set_recents(fake::recents());
            spot.on = true;
        } else {
            spot.on = store.pref("conta").as_deref() == Some("1")
                && store.pref("clientID").is_some_and(|c| spotify::valid_client(&c));
        }
        if spot.on {
            spot.login = Login::On;
        }
        Self(Arc::new(Inner {
            http: agent(cfg.https_only),
            net: Pool::new(3, "discko-rede", false),
            art: Pool::new(2, "discko-capas", true),
            disk: Pool::new(1, "discko-disco", false),
            store,
            covers: Mutex::default(),
            lyrics: Mutex::default(),
            search: Mutex::default(),
            spot: Mutex::new(spot),
            renew: Mutex::default(),
            update: Mutex::default(),
            notify,
            cfg,
        }))
    }

    /// Vazio e `Ready`: não existe letra sincronizada.
    pub fn lyrics(&self, t: &Track) -> Load<Vec<Verse>> { self.0.lyrics(t) }
    /// Capa reduzida para caber em `max` pixels. `None`: ainda não chegou, ou falhou.
    pub fn cover(&self, art: &Art, max: u32) -> Option<Pixels> { self.0.cover(art, max) }
    /// Capa procurada pelo nome e pelo artista, para quando o navegador não manda uma boa.
    pub fn web_cover(&self, t: &Track, max: u32) -> Option<Pixels> { self.0.web_cover(t, max) }

    /// Chamar a cada troca de estado; guarda os últimos álbuns.
    pub fn note(&self, p: &Playback) {
        let title = p.track.as_ref().map_or("", |t| t.title.as_str());
        let passing = {
            let mut s = lock(&self.0.spot);
            if s.title != title {
                s.title = title.into();
                // de mentira: a fila anda junto com o player de mentira
                if self.0.cfg.fake {
                    s.queue.advance(title);
                }
            }
            s.jump.active
        };
        // as músicas do meio de um pulo não entram nos recentes
        let passing = passing
            && self.jumping().is_some_and(|i| p.track.as_ref().is_none_or(|t| t.key != i.uri && t.title != i.title));
        if let Some(t) = &p.track {
            self.0.check_file(&t.art);
        }
        if !passing {
            self.0.remember(p);
        }
    }
    /// Do mais recente para o mais antigo, um por álbum.
    pub fn recents(&self) -> Vec<Item> { self.0.store.recents() }

    /// Endereço que a pessoa cola no app dela no painel do Spotify.
    pub fn redirect(&self) -> &'static str { REDIRECT }
    pub fn login(&self) -> Login { lock(&self.0.spot).login.clone() }
    /// Abre o navegador para autorizar. Client ID com 32 letras e números.
    pub fn connect(&self, client_id: &str) { self.0.connect(client_id) }
    pub fn disconnect(&self) { self.0.disconnect() }
    pub fn queue(&self) -> Load<Vec<Item>> { self.0.queue() }
    pub fn playlists(&self) -> Load<Vec<Item>> { self.0.playlists() }
    /// Músicas de uma playlist ou álbum.
    pub fn tracks(&self, uri: &str) -> Load<Vec<Item>> { self.0.tracks(uri) }
    pub fn search(&self, q: &str) -> Load<Vec<Item>> { self.0.search(q) }
    /// Toca a faixa e segue pela lista dela. `context` vazio: só a faixa.
    pub fn play(&self, uri: &str, context: &str) { self.0.play(uri, context) }
    /// Vai até a música `n` (0 é a próxima) da fila lida por último.
    pub fn play_from_queue(&self, n: usize) { self.0.play_from_queue(n) }
    pub fn enqueue(&self, uri: &str) { self.0.enqueue(uri) }
    /// A fila mudou lá fora (trocou de música).
    pub fn refresh_queue(&self) { self.0.refresh_queue() }

    /// Enquanto `play_from_queue` avança: a música de destino (dá para mostrar já ela e esconder as do meio).
    pub fn jumping(&self) -> Option<Item> { self.0.jumping() }
    /// A pessoa mexeu no player (pausa, próxima…): para de avançar.
    pub fn cancel_jump(&self) { self.0.cancel_jump() }
    /// A frase da última ação que não deu certo (tocar, enfileirar…), uma vez só.
    pub fn notice(&self) -> Option<String> { lock(&self.0.spot).notice.take() }
    /// O player está no DJ (as músicas vêm encurtadas): a letra usa a gravação inteira.
    pub fn set_dj(&self, on: bool) { lock(&self.0.spot).dj = on }

    /// Trocou o idioma: "32 músicas" já vem escrito nas listas, então elas são pedidas de novo.
    pub fn retell(&self) {
        lock(&self.0.spot).retell();
    }

    /// Passa a procurar versão nova, uma vez por dia.
    pub fn watch_updates(&self) { self.0.watch_updates(Duration::from_secs(8)) }
    pub fn update(&self) -> Update { self.0.update() }
    /// Baixa e troca. Quando `update` virar `Closing`, feche a janela e chame `relaunch`.
    pub fn install_update(&self) { self.0.install_update() }

    /// Preferências, gravadas sozinhas.
    pub fn pref(&self, key: &str) -> Option<String> { self.0.store.pref(key) }
    pub fn set_pref(&self, key: &str, value: &str) { self.0.set_pref(key, value) }
}
impl Drop for Cloud {
    fn drop(&mut self) {
        lock(&self.0.spot).attempt += 1; // solta a porta de resposta
        self.0.net.stop();
        self.0.art.stop();
        self.0.disk.stop();
        self.0.save();
    }
}
