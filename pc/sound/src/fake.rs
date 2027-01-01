//! Fake player (`DISCKO_FAKE=1`): ten made-up tracks, covers drawn here, every command. Makes no sound and touches no app.
use crate::{core::{Act, Reading}, worker::{Again, Change, Msg, System}};
use base::*;
use std::{sync::{Arc, OnceLock, mpsc::Sender}, time::{Duration, Instant}};

const ID: &str = "fake";
/// Title, artist, album, seconds.
const TRACKS: [(&str, &str, &str, u64); 10] = [
    ("Maré de Vidro", "Lua Ferraz", "Maré de Vidro", 213), ("Segunda sem Pressa", "Os Vizinhos do Térreo", "Quintal Aberto", 187),
    ("Neon na Garoa", "Avenida 23", "Última Sessão", 242), ("Café às Três", "Nina Prado Trio", "Sala Pequena", 318),
    ("Farol", "Tomás e o Vento", "Costa Norte", 201), ("Dança do Elevador", "Baile Lunar", "Pista Dois", 176),
    ("Carta que Não Mandei para Ninguém numa Noite de Domingo", "Irene Vasques", "Correio Lento", 264), ("Órbita", "Satélite Clube", "Volta Completa", 295),
    ("Pé de Manga", "Dona Celeste", "Terreiro", 154), ("Boa Noite, Cidade", "Avenida 23", "Última Sessão", 229),
];

pub struct Fake { tx: Sender<Msg>, i: usize, playing: bool, pos: u64, at: Instant, volume: u8, shuffle: bool, repeat: Repeat, dice: u32 }
impl Fake {
    fn end(&self) -> u64 { TRACKS[self.i].3 * 1000 }
    fn now(&self) -> u64 { self.pos + if self.playing { self.at.elapsed().as_millis() as u64 } else { 0 } }
    fn go(&mut self, i: usize) { (self.i, self.pos, self.at) = (i, 0, Instant::now()); }
    fn step(&mut self, by: usize) {
        let n = TRACKS.len();
        let by = if self.shuffle { self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); 1 + (self.dice >> 16) as usize % (n - 1) } else { by };
        self.go((self.i + by) % n);
    }
    /// The track ended: carries on like a real app.
    fn tick(&mut self) {
        while self.playing && self.now() >= self.end() {
            if self.repeat == Repeat::One { self.go(self.i); } else {
                let last = self.i == TRACKS.len() - 1 && !self.shuffle;
                self.step(1);
                if last && self.repeat == Repeat::Off { self.playing = false; }
            }
        }
    }
}
impl System for Fake {
    fn start(tx: Sender<Msg>) -> Option<Self> {
        // the other covers are ready before the person skips
        let _ = std::thread::Builder::new().name("discko-capas".into()).spawn(|| for i in 0..TRACKS.len() { cover(i); });
        Some(Self { tx, i: 0, playing: true, pos: 0, at: Instant::now(), volume: 60, shuffle: false, repeat: Repeat::Off, dice: 7 })
    }
    fn read(&mut self, _: &Msg, again: &mut Again) -> Vec<Change> {
        self.tick();
        if self.playing { again.push((Duration::from_millis(self.end().saturating_sub(self.now()) + 5), Msg::List)); }
        let (title, artist, album, _) = TRACKS[self.i];
        vec![Change::Open(Reading { id: ID.into(), launch: String::new(), video: false, play: Playback {
            track: Some(Track { key: uri(self.i), title: title.into(), artist: artist.into(), album: album.into(), art: Art::Bytes(cover(self.i)), duration_ms: self.end() }),
            playing: self.playing, position_ms: self.pos, at: self.at, volume: Some(self.volume), shuffle: Some(self.shuffle), repeat: Some(self.repeat), can_seek: true, app: "Spotify".into(), spotify: true,
        } })]
    }
    fn act(&mut self, _: &str, act: &Act) {
        self.tick();
        (self.pos, self.at) = (self.now(), Instant::now());
        match act {
            Act::Play => self.playing = true,
            Act::Pause => self.playing = false,
            Act::Next => self.step(1),
            Act::Previous => if self.pos > 3000 { self.pos = 0 } else { self.go((self.i + TRACKS.len() - 1) % TRACKS.len()) },
            Act::Seek(ms) => self.pos = *ms,
            Act::Volume(v) => self.volume = *v,
            Act::Shuffle(on) => self.shuffle = *on,
            Act::Repeat(m) => self.repeat = *m,
            // any address always lands on the same made-up track
            Act::Uri(u) => { let i = (0..TRACKS.len()).find(|i| uri(*i) == *u).unwrap_or_else(|| u.bytes().fold(0, |a, b| (a * 31 + b as usize) % 9973) % TRACKS.len()); self.go(i); self.playing = true; }
            Act::Open => {}
        }
        let _ = self.tx.send(Msg::List);
    }
    fn launch(&mut self, _: Option<&str>, _: &str, _: &Act) {}
}

fn uri(i: usize) -> String { format!("spotify:track:discko{i}") }

/// Abstract cover: a gradient background and a different figure per track.
fn cover(i: usize) -> Arc<[u8]> {
    static MADE: [OnceLock<Arc<[u8]>>; 10] = [const { OnceLock::new() }; 10];
    // top color, bottom color, figure
    const INK: [[u32; 3]; 10] = [[0x0b3c5d, 0x5fc9c4, 0xf4f1de], [0xf2a65a, 0xb23a48, 0xfff1d0], [0x1a0b2e, 0x8f2d8a, 0x3ce7f2], [0x2d1e17, 0x7a5234, 0xe8d3b0], [0xe9c46a, 0x2a6f97, 0xffffff],
        [0x2b1055, 0xd53a9d, 0xffe14d], [0xdfe3e6, 0x8796a5, 0x7b2d26], [0x05070f, 0x26346b, 0xff8552], [0x1e5631, 0xa4c639, 0xffb627], [0x101935, 0x564787, 0xf9dc5c]];
    MADE[i].get_or_init(|| {
        let rgb = |c: u32| [(c >> 16) as u8 as f32, (c >> 8) as u8 as f32, c as u8 as f32];
        let [top, low, ink] = INK[i].map(rgb);
        const N: u32 = 512;
        let img = image::RgbImage::from_fn(N, N, |x, y| {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let (dx, dy) = (u - 0.5, v - 0.5);
            let (r, a) = (dx.hypot(dy), dy.atan2(dx));
            // distance to the figure: negative inside
            let d = match i {
                0 => (v - 0.62 - 0.05 * (u * 14.0).sin()).abs().min((v - 0.76 - 0.05 * (u * 14.0 + 1.5).sin()).abs()).min((v - 0.48 - 0.05 * (u * 14.0 - 1.5).sin()).abs()) - 0.018,
                1 => (dx.abs() - 0.26).max(dy.abs() - 0.26).abs() - 0.03,
                2 => ((u * 6.0 + v * 2.0).fract() - 0.5).abs() / 6.0 - 0.012,
                3 => (r - 0.24).abs().min((r - 0.12).abs()) - 0.02,
                4 => (dx.abs() - 0.03 - (v - 0.2) * 0.12).max(0.22 - v).max(v - 0.85),
                5 => ((u * 5.0).fract() - 0.5).hypot((v * 5.0).fract() - 0.5) / 5.0 - 0.055,
                6 => (dx.abs() - 0.32).max(dy.abs() - 0.21).max(-((dy + 0.21 - (0.32 - dx.abs()) * 0.7).abs() - 0.012)),
                7 => (r - 0.13).min(((dx * 0.9 + dy * 0.45).hypot((dy * 0.9 - dx * 0.45) * 3.0) - 0.36).abs() - 0.012),
                8 => r - 0.24 - 0.07 * (a * 8.0).cos(),
                _ => (r - 0.25).max(0.23 - (dx - 0.11).hypot(dy + 0.05)),
            };
            let cover = (0.5 - d * N as f32 * 0.7).clamp(0.0, 1.0) * 0.92;
            // a fine grain hides the gradient's banding
            let grain = (x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263)).wrapping_mul(1_274_126_177) >> 29) as f32 - 3.5;
            image::Rgb(std::array::from_fn(|c| { let back = top[c] + (low[c] - top[c]) * (v * 0.85 + u * 0.15); (back + (ink[c] - back) * cover + grain * 0.7).clamp(0.0, 255.0) as u8 }))
        });
        let mut out = std::io::Cursor::new(vec![]);
        let _ = image::DynamicImage::ImageRgb8(img).write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90));
        out.into_inner().into()
    }).clone()
}

#[cfg(test)]
mod tests {
    use crate::Players;
    use base::*;
    use std::{sync::{Arc, atomic::{AtomicUsize, Ordering}}, time::{Duration, Instant}};

    fn wait(p: &Players, what: &str, ok: impl Fn(&Playback) -> bool) -> Playback {
        let until = Instant::now() + Duration::from_secs(10);
        loop { let n = p.now(); if ok(&n) { return n; } assert!(Instant::now() < until, "never arrived: {what} ({n:?})"); std::thread::sleep(Duration::from_millis(5)); }
    }
    fn title(p: &Playback) -> &str { p.track.as_ref().map_or("", |t| &t.title) }

    #[test]
    fn every_command() {
        let calls = Arc::new(AtomicUsize::new(0)); let c = calls.clone();
        let p = Players::with::<super::Fake>(Arc::new(move || { c.fetch_add(1, Ordering::Relaxed); }), None);
        let n = wait(&p, "track", |n| n.track.is_some());
        assert!(n.playing && n.spotify && n.can_seek && !p.closed()); assert_eq!(p.sources().len(), 1);
        assert!(calls.load(Ordering::Relaxed) > 0);
        p.send(Command::Volume(33)); assert_eq!(p.now().volume, Some(33));
        p.send(Command::PlayPause); assert!(!p.now().playing); let still = p.now().position();
        std::thread::sleep(Duration::from_millis(60)); assert_eq!(p.now().position(), still);
        p.send(Command::PlayPause); assert!(p.now().playing);
        p.send(Command::Next); wait(&p, "next", |n| title(n) == "Segunda sem Pressa");
        p.send(Command::Previous); wait(&p, "anterior", |n| title(n) == "Maré de Vidro");
        p.send(Command::Repeat(Repeat::One)); assert_eq!(p.now().repeat, Some(Repeat::One));
        // at the end, the next track comes in by itself
        p.send(Command::Repeat(Repeat::Off)); p.send(Command::Seek(212_900)); assert!(p.now().position() >= 212_900);
        wait(&p, "end of the track", |n| title(n) == "Segunda sem Pressa" && n.position() < 2000);
        p.send(Command::Play("spotify:track:discko7".into())); wait(&p, "address", |n| title(n) == "Órbita");
        p.send(Command::Shuffle(true)); p.send(Command::Next); wait(&p, "shuffle", |n| title(n) != "Órbita" && n.shuffle == Some(true));
        // once the optimism expires, the player tells the same story
        std::thread::sleep(Duration::from_millis(2300)); let n = p.now();
        assert_eq!((n.volume, n.shuffle, n.repeat, n.playing), (Some(33), Some(true), Some(Repeat::Off), true));
        // stopped, no one is woken
        let before = calls.load(Ordering::Relaxed); std::thread::sleep(Duration::from_millis(500)); assert_eq!(calls.load(Ordering::Relaxed), before);
    }
    #[test]
    fn covers() {
        let all: std::collections::HashSet<_> = (0..10).map(super::cover).collect(); assert_eq!(all.len(), 10);
        for (i, c) in (0..10).map(|i| (i, super::cover(i))) {
            let img = image::load_from_memory(&c).unwrap(); assert_eq!((img.width(), img.height()), (512, 512));
            if let Ok(d) = std::env::var("CAPAS") { std::fs::write(format!("{d}/capa{i}.jpg"), &c).unwrap(); }
        }
    }
}
