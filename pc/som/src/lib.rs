//! De onde vem a música: Windows (SMTC) e Linux (MPRIS), mais o Spotifast nos dois.
mod apps;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod clock;
mod core;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod cover;
mod fake;
mod keep;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod system;
#[cfg(target_os = "windows")]
mod audio;
#[cfg(target_os = "windows")]
mod process;
mod worker;

use base::*;
use std::{sync::mpsc::{Sender, channel}, thread::JoinHandle, time::Instant};
use worker::{Msg, Shared};

pub use apps::web;

/// Um app de música aberto agora.
#[derive(Clone, Debug, PartialEq)]
pub struct Source { pub id: String, pub name: String }

pub struct Players { shared: Shared, tx: Sender<Msg>, thread: Option<JoinHandle<()>> }
impl Players {
    /// Começa a ouvir em segundo plano. `DISCKO_FAKE=1`: player de mentira, não toca em nada do computador.
    pub fn start(notify: Notify) -> Self {
        // no Mac só existe o de mentira: quem cuida da música lá é o app nativo
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if std::env::var("DISCKO_FAKE").as_deref() != Ok("1") { return Self::with::<system::Real>(notify, keep::folder()); }
        Self::with::<fake::Fake>(notify, None)
    }
    fn with<S: worker::System>(notify: Notify, folder: Option<std::path::PathBuf>) -> Self {
        let (tx, rx) = channel();
        let shared = Shared::new(folder.as_deref().and_then(keep::load));
        let (s, t) = (shared.clone(), tx.clone());
        let thread = std::thread::Builder::new().name("discko-som".into()).spawn(move || worker::run::<S>(s, t, rx, notify, folder)).ok();
        Self { shared, tx, thread }
    }
    pub fn now(&self) -> Playback { self.shared.core().view(Instant::now()) }
    /// Volta na hora; o estado novo aparece logo em `now`.
    pub fn send(&self, c: Command) {
        self.shared.command(c, Instant::now());
        let _ = self.tx.send(Msg::Command);
    }
    /// Os abertos agora, os de música antes dos navegadores.
    pub fn sources(&self) -> Vec<Source> { self.shared.core().sources() }
    /// `None`: automático (quem estiver tocando).
    pub fn choose(&self, id: Option<String>) {
        self.shared.core().choose(id);
        let _ = self.tx.send(Msg::Command);
    }
    /// O app da faixa à mostra está fechado: `PlayPause` abre ele de novo, o resto não faz nada.
    pub fn closed(&self) -> bool { self.shared.core().closed() }
}
/// Guarda a última faixa antes de sair.
impl Drop for Players {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        // um app de música travado não pode segurar a saída do Discko
        let until = Instant::now() + std::time::Duration::from_secs(1);
        if let Some(t) = self.thread.take() {
            while !t.is_finished() && Instant::now() < until { std::thread::sleep(std::time::Duration::from_millis(5)); }
            if t.is_finished() { let _ = t.join(); }
        }
    }
}
