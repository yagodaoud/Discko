//! Internet and disk: lyrics, covers, Spotify account, recents and preferences. Nothing here blocks the window:
//! each read returns what it already has and calls `Notify` when the rest arrives.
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
pub enum Login { #[default] Off, /// Waiting for the person to authorize in the browser.
    Waiting, On, Failed(String) }

const REDIRECT: &str = "http://127.0.0.1:8989/login";

/// Addresses, folders and timings. Only tests change them.
struct Config {
    accounts: String,
    api: String,
    lrclib: String,
    ytm: String,
    itunes: String,
    /// Where to see what the latest version is.
    releases: String,
    port: u16,
    config_dir: PathBuf,
    cache_dir: PathBuf,
    vault: Box<dyn disk::Vault>,
    /// Opens the browser.
    open: Box<dyn Fn(&str) -> bool + Send + Sync>,
    https_only: bool,
    fake: bool,
    /// Gap between one skip and the next in the queue.
    gap: Duration,
    /// How long to wait before checking whether the skip got there.
    check: Duration,
    debounce: Duration,
    /// After a song change, the queue takes a moment to change on Spotify.
    settle: Duration,
    retry: Duration,
    /// When to retry what failed.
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
    /// Internet requests, covers and disk: separate, so one doesn't delay the other.
    net: Pool,
    art: Pool,
    disk: Pool,
    store: store::Store,
    covers: Mutex<covers::Covers>,
    lyrics: Mutex<lyrics::Lyrics>,
    search: Mutex<search::Search>,
    spot: Mutex<library::Spot>,
    /// One refresh at a time.
    renew: Mutex<()>,
    update: Mutex<update::State>,
}

// `ring` compiles anywhere without cmake; the warning is only about lacking post-quantum key exchange
#[allow(deprecated)]
fn agent(https_only: bool) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier) // whatever the system trusts counts (antivirus, company proxy)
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
        config = config.proxy(None); // tests: the server is local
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

    /// Empty and `Ready`: there are no synced lyrics.
    pub fn lyrics(&self, t: &Track) -> Load<Vec<Verse>> { self.0.lyrics(t) }
    /// Cover reduced to fit in `max` pixels. `None`: hasn't arrived yet, or failed.
    pub fn cover(&self, art: &Art, max: u32) -> Option<Pixels> { self.0.cover(art, max) }
    /// Cover looked up by name and artist, for when the browser doesn't send a good one.
    pub fn web_cover(&self, t: &Track, max: u32) -> Option<Pixels> { self.0.web_cover(t, max) }

    /// Call at every state change; keeps the latest albums.
    pub fn note(&self, p: &Playback) {
        let title = p.track.as_ref().map_or("", |t| t.title.as_str());
        let passing = {
            let mut s = lock(&self.0.spot);
            if s.title != title {
                s.title = title.into();
                // fake: the queue moves along with the fake player
                if self.0.cfg.fake {
                    s.queue.advance(title);
                }
            }
            s.jump.active
        };
        // songs in the middle of a jump don't enter the recents
        let passing = passing
            && self.jumping().is_some_and(|i| p.track.as_ref().is_none_or(|t| t.key != i.uri && t.title != i.title));
        if let Some(t) = &p.track {
            self.0.check_file(&t.art);
        }
        if !passing {
            self.0.remember(p);
        }
    }
    /// Newest to oldest, one per album.
    pub fn recents(&self) -> Vec<Item> { self.0.store.recents() }

    /// Address the person pastes into their own app in the Spotify dashboard.
    pub fn redirect(&self) -> &'static str { REDIRECT }
    pub fn login(&self) -> Login { lock(&self.0.spot).login.clone() }
    /// Opens the browser to authorize. Client ID with 32 letters and digits.
    pub fn connect(&self, client_id: &str) { self.0.connect(client_id) }
    pub fn disconnect(&self) { self.0.disconnect() }
    pub fn queue(&self) -> Load<Vec<Item>> { self.0.queue() }
    pub fn playlists(&self) -> Load<Vec<Item>> { self.0.playlists() }
    /// Songs of a playlist or album.
    pub fn tracks(&self, uri: &str) -> Load<Vec<Item>> { self.0.tracks(uri) }
    pub fn search(&self, q: &str) -> Load<Vec<Item>> { self.0.search(q) }
    /// Plays the track and carries on through its list. Empty `context`: just the track.
    pub fn play(&self, uri: &str, context: &str) { self.0.play(uri, context) }
    /// Goes to song `n` (0 is the next) of the queue last read.
    pub fn play_from_queue(&self, n: usize) { self.0.play_from_queue(n) }
    pub fn enqueue(&self, uri: &str) { self.0.enqueue(uri) }
    /// The queue changed out there (the song changed).
    pub fn refresh_queue(&self) { self.0.refresh_queue() }

    /// While `play_from_queue` advances: the target song (so it can be shown already, hiding the ones in between).
    pub fn jumping(&self) -> Option<Item> { self.0.jumping() }
    /// The person touched the player (pause, next…): stop advancing.
    pub fn cancel_jump(&self) { self.0.cancel_jump() }
    /// The message of the last action that failed (playing, queueing…), just once.
    pub fn notice(&self) -> Option<String> { lock(&self.0.spot).notice.take() }
    /// The player is on the DJ (songs come shortened): the lyrics use the full recording.
    pub fn set_dj(&self, on: bool) { lock(&self.0.spot).dj = on }

    /// The language changed: "32 songs" already comes written in the lists, so they are requested again.
    pub fn retell(&self) {
        lock(&self.0.spot).retell();
    }

    /// Starts looking for a new version, once a day.
    pub fn watch_updates(&self) { self.0.watch_updates(Duration::from_secs(8)) }
    pub fn update(&self) -> Update { self.0.update() }
    /// Downloads and swaps. When `update` becomes `Closing`, close the window and call `relaunch`.
    pub fn install_update(&self) { self.0.install_update() }

    /// Preferences, saved on their own.
    pub fn pref(&self, key: &str) -> Option<String> { self.0.store.pref(key) }
    pub fn set_pref(&self, key: &str, value: &str) { self.0.set_pref(key, value) }
}
impl Drop for Cloud {
    fn drop(&mut self) {
        lock(&self.0.spot).attempt += 1; // releases the callback port
        self.0.net.stop();
        self.0.art.stop();
        self.0.disk.stop();
        self.0.save();
    }
}
