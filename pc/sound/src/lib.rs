//! Where the music comes from: Windows (SMTC) and Linux (MPRIS), plus Spotifast on both.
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

/// A music app open right now.
#[derive(Clone, Debug, PartialEq)]
pub struct Source { pub id: String, pub name: String }

pub struct Players { shared: Shared, tx: Sender<Msg>, thread: Option<JoinHandle<()>> }
impl Players {
    /// Starts listening in the background. `DISCKO_FAKE=1`: fake player, touches nothing on the computer.
    pub fn start(notify: Notify) -> Self {
        // on the Mac there is only the fake one: the native app takes care of music there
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
    /// Returns right away; the new state soon shows up in `now`.
    pub fn send(&self, c: Command) {
        self.shared.command(c, Instant::now());
        let _ = self.tx.send(Msg::Command);
    }
    /// The ones open now, music apps before browsers.
    pub fn sources(&self) -> Vec<Source> { self.shared.core().sources() }
    /// `None`: automatic (whoever is playing).
    pub fn choose(&self, id: Option<String>) {
        self.shared.core().choose(id);
        let _ = self.tx.send(Msg::Command);
    }
    /// The app of the track on show is closed: `PlayPause` opens it again, the rest does nothing.
    pub fn closed(&self) -> bool { self.shared.core().closed() }
}
/// Saves the last track before quitting.
impl Drop for Players {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        // a stuck music app can't hold up Discko's exit
        let until = Instant::now() + std::time::Duration::from_secs(1);
        if let Some(t) = self.thread.take() {
            while !t.is_finished() && Instant::now() < until { std::thread::sleep(std::time::Duration::from_millis(5)); }
            if t.is_finished() { let _ = t.join(); }
        }
    }
}
