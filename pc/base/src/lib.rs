//! Types that Discko's parts exchange. Change it here and it changes for everyone.
pub mod language;
pub use language::{tr, tr1, trn};

use std::{path::PathBuf, sync::Arc, time::Instant};

/// Called from any thread when there is news: the window redraws.
pub type Notify = Arc<dyn Fn() + Send + Sync>;
pub type Pixels = Arc<image::RgbaImage>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Art {
    #[default]
    None,
    /// https only.
    Url(String),
    File(PathBuf),
    /// Compressed image (that's how Windows hands over the cover).
    Bytes(Arc<[u8]>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// Equal for as long as it's the same track. It's the `spotify:track:…` address when that is known.
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Art,
    /// 0: unknown.
    pub duration_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat { #[default] Off, All, One }

/// What the music app is doing. `None` in a field: the app doesn't offer it, and the button goes away.
#[derive(Clone, Debug)]
pub struct Playback {
    pub track: Option<Track>,
    pub playing: bool,
    /// Position at the instant `at`; see `position`.
    pub position_ms: u64,
    pub at: Instant,
    pub volume: Option<u8>,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub can_seek: bool,
    /// Name to show: "Spotify", "Spotifast", "Apple Music"…
    pub app: String,
    /// Understands `spotify:` addresses.
    pub spotify: bool,
}
impl Default for Playback {
    fn default() -> Self {
        Self { track: None, playing: false, position_ms: 0, at: Instant::now(), volume: None, shuffle: None, repeat: None, can_seek: false, app: String::new(), spotify: false }
    }
}
impl Playback {
    /// Position now, never past the end.
    pub fn position(&self) -> u64 {
        let p = self.position_ms + if self.playing { self.at.elapsed().as_millis() as u64 } else { 0 };
        match self.track.as_ref().map_or(0, |t| t.duration_ms) { 0 => p, d => p.min(d) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    Seek(u64),
    Volume(u8),
    Shuffle(bool),
    Repeat(Repeat),
    /// Plays a `spotify:` address.
    Play(String),
    /// Brings the music app forward (or opens it).
    Open,
}

/// A list row: track, playlist, album or artist.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub uri: String,
    pub title: String,
    /// Below the title: artist, "32 songs", "Album · Someone"…
    pub subtitle: String,
    pub album: String,
    pub art: Art,
    pub kind: Kind,
    pub duration_ms: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Track, Playlist, Album, Artist }

/// A request that arrives later.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Load<T> {
    #[default]
    Loading,
    Ready(T),
    /// A sentence ready to show.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verse { pub at_ms: u64, pub text: String }
