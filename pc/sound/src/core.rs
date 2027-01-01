//! The decisions, with no system at all: who is on the platter, what to show right after a command, and the last
//! track when the music app closes.
use crate::{Source, apps};
use base::*;
use std::time::{Duration, Instant};

/// How long what the person just ordered holds against late readings.
pub const HOLD: Duration = Duration::from_millis(2000);

/// What an app reported in the last reading.
#[derive(Clone, Debug)]
pub struct Reading {
    pub id: String,
    /// How to reopen it after it closes.
    pub launch: String,
    pub video: bool,
    pub play: Playback,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act { Play, Pause, Next, Previous, Seek(u64), Volume(u8), Shuffle(bool), Repeat(Repeat), Uri(String), Open }

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Do { id: String, act: Act },
    /// The app is closed: opens it and, once it responds, sends. Without `id`: any that speaks `spotify:`.
    Wake { id: Option<String>, launch: String, act: Act },
}

struct App { r: Reading, /// Order in which it started playing.
    began: u64 }
struct Moved { pos: u64, at: Instant, key: String }
struct Pending<T> { want: T, until: Instant }
fn live<T: Clone>(p: &Option<Pending<T>>, now: Instant) -> Option<T> { p.as_ref().filter(|p| now < p.until).map(|p| p.want.clone()) }

#[derive(Default)]
pub struct Core {
    apps: Vec<App>,
    choice: Option<String>,
    current: Option<String>,
    /// Last track of a music app, stopped when it closes.
    held: Option<Reading>,
    turn: u64,
    /// The person paused: only an app that starts playing after that takes the place.
    quiet: u64,
    play: Option<Pending<bool>>, moved: Option<Pending<std::sync::Arc<Moved>>>, volume: Option<Pending<u8>>, shuffle: Option<Pending<bool>>, repeat: Option<Pending<Repeat>>,
}

pub fn position(p: &Playback, now: Instant) -> u64 {
    let v = p.position_ms + if p.playing { now.saturating_duration_since(p.at).as_millis() as u64 } else { 0 };
    match p.track.as_ref().map_or(0, |t| t.duration_ms) { 0 => v, d => v.min(d) }
}
fn key(p: &Playback) -> &str { p.track.as_ref().map_or("", |t| &t.key) }

impl Core {
    pub fn new(held: Option<Reading>) -> Self { Self { current: held.as_ref().map(|h| h.id.clone()), held, ..Default::default() } }

    fn app(&self, id: &str) -> Option<&App> { self.apps.iter().find(|a| a.r.id == id) }
    /// The app on show, if it is open and has a track.
    fn showing(&self) -> Option<&Reading> { self.current.as_deref().and_then(|id| self.app(id)).map(|a| &a.r).filter(|r| r.play.track.is_some()) }
    fn resting(&self) -> Option<&Reading> { self.held.as_ref().filter(|h| self.current.as_ref() == Some(&h.id)) }
    pub fn closed(&self) -> bool { self.current.as_deref().is_none_or(|id| self.app(id).is_none()) }
    pub fn held(&self) -> Option<&Reading> { self.held.as_ref() }

    pub fn update(&mut self, mut r: Reading, now: Instant) {
        let old = self.apps.iter().position(|a| a.r.id == r.id);
        if let (Some(i), Some(t)) = (old, &mut r.play.track) && t.art == Art::None && let Some(o) = &self.apps[i].r.play.track && o.key == t.key { t.art = o.art.clone(); }
        let was = old.is_some_and(|i| self.apps[i].r.play.playing);
        let began = if r.play.playing && !was { self.turn += 1; self.turn } else { old.map_or(0, |i| self.apps[i].began) };
        match old { Some(i) => self.apps[i] = App { r, began }, None => self.apps.push(App { r, began }) }
        self.settle(now);
    }
    pub fn remove(&mut self, id: &str, now: Instant) {
        self.apps.retain(|a| a.r.id != id);
        self.settle(now);
    }
    /// Only these stay.
    pub fn only(&mut self, ids: &[String], now: Instant) {
        for id in self.apps.iter().map(|a| a.r.id.clone()).filter(|i| !ids.contains(i)).collect::<Vec<_>>() { self.remove(&id, now); }
    }
    pub fn choose(&mut self, id: Option<String>) { if self.choice != id { self.choice = id; self.quiet = 0; self.settle(Instant::now()); } }
    pub fn sources(&self) -> Vec<Source> {
        let mut v: Vec<_> = self.apps.iter().map(|a| (a.r.video, Source { id: a.r.id.clone(), name: a.r.play.app.clone() })).collect();
        v.sort_by_key(|(video, _)| *video);
        v.into_iter().map(|(_, s)| s).collect()
    }

    fn settle(&mut self, now: Instant) {
        let next = self.pick();
        if next != self.current { self.current = next; self.forget(); }
        if let Some(r) = self.showing().filter(|r| !r.video).cloned() { self.held = Some(r); }
        else if let Some(h) = &mut self.held && h.play.playing && self.apps.iter().all(|a| a.r.id != h.id || a.r.play.track.is_none()) {
            // closed midway: stopped where it was
            (h.play.position_ms, h.play.at, h.play.playing) = (position(&h.play, now), now, false);
        }
        // another track: the promised time belonged to the previous one
        if let Some(m) = &self.moved && self.showing().is_none_or(|r| key(&r.play) != m.want.key) { self.moved = None; }
    }
    fn forget(&mut self) { (self.play, self.moved, self.volume, self.shuffle, self.repeat) = (None, None, None, None, None); }

    fn pick(&self) -> Option<String> {
        if let Some(c) = &self.choice { return Some(c.clone()); }
        let id = |a: &App| a.r.id.clone();
        // In automatic, a video/ordinary browser tab never takes the platter; only music apps or tabs recognized as music (`video == false`).
        let playing = self.apps.iter().filter(|a| {
            !a.r.video && a.r.play.playing && a.began > self.quiet && a.r.play.track.is_some()
        }).max_by_key(|a| a.began);
        if let Some(a) = playing { return Some(id(a)); }
        // no one playing: the last one stays, even closed
        let current = self.current.as_deref();
        if self.showing().is_some_and(|r| !r.video) || self.resting().is_some() { return self.current.clone(); }
        let held = self.held.as_ref().map(|h| h.id.as_str());
        let with = |a: &&App| a.r.play.track.is_some() && !a.r.video;
        self.apps.iter().filter(with).find(|a| Some(a.r.id.as_str()) == held).or_else(|| self.apps.iter().find(with)).map(id)
            .or_else(|| held.map(Into::into))
            .or_else(|| self.apps.iter().find(|a| Some(a.r.id.as_str()) == current && a.r.play.track.is_some() && !a.r.video).map(id))
            .or_else(|| self.apps.iter().find(|a| !a.r.video).map(id))
    }

    /// What to show now.
    pub fn view(&self, now: Instant) -> Playback {
        let Some(r) = self.showing() else {
            let open = self.current.as_deref().and_then(|id| self.app(id));
            let mut p = match (self.resting(), open) {
                (Some(h), _) => h.play.clone(),
                (None, Some(a)) => a.r.play.clone(),
                (None, None) => { let a = apps::about(self.current.as_deref().unwrap_or_default(), ""); Playback { app: a.name, spotify: a.spotify, ..Default::default() } }
            };
            (p.position_ms, p.at, p.playing, p.can_seek) = (position(&p, now), now, false, false);
            return p;
        };
        let mut p = r.play.clone();
        if let Some(want) = live(&self.play, now) && want != p.playing { (p.position_ms, p.at, p.playing) = (position(&p, now), now, want); }
        if let Some(m) = live(&self.moved, now) { (p.position_ms, p.at) = (m.pos, m.at); }
        if let Some(v) = live(&self.volume, now) { p.volume = Some(v); }
        if let Some(v) = live(&self.shuffle, now) { p.shuffle = Some(v); }
        if let Some(v) = live(&self.repeat, now) { p.repeat = Some(v); }
        p
    }
    /// When a promise expires and the screen may change by itself.
    pub fn due(&self, now: Instant) -> Option<Instant> {
        [self.play.as_ref().map(|p| p.until), self.moved.as_ref().map(|p| p.until), self.volume.as_ref().map(|p| p.until), self.shuffle.as_ref().map(|p| p.until), self.repeat.as_ref().map(|p| p.until)]
            .into_iter().flatten().filter(|t| *t > now).min()
    }

    /// Shows the effect right away and says what to send to the app.
    pub fn sent(&mut self, c: Command, now: Instant) -> Option<Order> {
        let until = now + HOLD;
        if let Command::Play(uri) = c {
            if !apps::is_uri(&uri) { return None; }
            let act = Act::Uri(uri);
            let open = self.current.as_deref().and_then(|id| self.app(id)).filter(|a| a.r.play.spotify).or_else(|| self.apps.iter().find(|a| a.r.play.spotify));
            if let Some(a) = open { return Some(Order::Do { id: a.r.id.clone(), act }); }
            let h = self.held.as_ref().filter(|h| h.play.spotify);
            return Some(Order::Wake { id: h.map(|h| h.id.clone()), launch: h.map(|h| h.launch.clone()).unwrap_or_default(), act });
        }
        let Some(r) = self.showing() else {
            let act = match c { Command::PlayPause => Act::Play, Command::Open => Act::Open, _ => return None }; // the rest wakes no one
            if let Some(a) = self.current.as_deref().and_then(|id| self.app(id)) { return Some(Order::Do { id: a.r.id.clone(), act }); }
            let launch = self.resting().map(|h| h.launch.clone()).unwrap_or_default();
            return Some(Order::Wake { id: self.current.clone(), launch, act });
        };
        let (id, v) = (r.id.clone(), self.view(now));
        let end = v.track.as_ref().map_or(0, |t| t.duration_ms);
        let mut jump = |pos: u64| self.moved = Some(Pending { want: std::sync::Arc::new(Moved { pos, at: now, key: key(&v).into() }), until });
        let act = match c {
            Command::PlayPause => {
                jump(position(&v, now));
                self.play = Some(Pending { want: !v.playing, until });
                if v.playing { self.quiet = self.turn; Act::Pause } else { self.quiet = 0; Act::Play }
            }
            Command::Next => { jump(0); Act::Next }
            Command::Previous => { jump(0); Act::Previous }
            Command::Seek(ms) => {
                if !v.can_seek { return None; }
                let ms = if end > 0 { ms.min(end) } else { ms };
                jump(ms); Act::Seek(ms)
            }
            Command::Volume(n) => { v.volume?; let n = n.min(100); self.volume = Some(Pending { want: n, until }); Act::Volume(n) }
            Command::Shuffle(on) => { v.shuffle?; self.shuffle = Some(Pending { want: on, until }); Act::Shuffle(on) }
            Command::Repeat(m) => { v.repeat?; self.repeat = Some(Pending { want: m, until }); Act::Repeat(m) }
            Command::Open => Act::Open,
            Command::Play(_) => return None,
        };
        Some(Order::Do { id, act })
    }
    pub fn reading(&self, id: &str) -> Option<&Reading> { self.app(id).map(|a| &a.r) }
    pub fn find_spotify(&self) -> Option<&Reading> { self.apps.iter().map(|a| &a.r).find(|r| r.play.spotify) }
}

/// Puts it in the queue. Dragging the volume or the needle creates dozens of requests: only the last one matters.
pub fn queue(q: &mut std::collections::VecDeque<Order>, o: Order) {
    let kind = |o: &Order| match o { Order::Do { id, act: Act::Seek(_) } => Some((id.clone(), 0)), Order::Do { id, act: Act::Volume(_) } => Some((id.clone(), 1)), _ => None };
    if let Some(k) = kind(&o) {
        // without passing over another command: seek, skip and seek are three things
        for i in (0..q.len()).rev() {
            match kind(&q[i]) { Some(x) if x == k => { q[i] = o; return; } Some(_) => {} None => break }
        }
    }
    q.push_back(o);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(k: &str) -> Track { Track { key: k.into(), title: k.into(), artist: "Alguém".into(), duration_ms: 200_000, ..Default::default() } }
    fn app(id: &str, k: &str, playing: bool, now: Instant) -> Reading {
        let a = apps::about(id, "");
        Reading { id: id.into(), launch: format!("/{id}"), video: a.video, play: Playback { track: (!k.is_empty()).then(|| track(k)), playing, position_ms: 10_000, at: now, volume: Some(50), shuffle: Some(false), repeat: Some(Repeat::Off), can_seek: true, app: a.name, spotify: a.spotify } }
    }
    fn s(n: u64) -> Duration { Duration::from_secs(n) }
    fn title(c: &Core, t: Instant) -> String { c.view(t).track.map(|t| t.title).unwrap_or_default() }

    #[test]
    fn who_plays_wins() {
        let t = Instant::now(); let mut c = Core::default();
        assert!(c.view(t).track.is_none());
        c.update(app("spotify", "a", false, t), t); assert_eq!(title(&c, t), "a");
        c.update(app("rhythmbox", "b", true, t), t); assert_eq!(title(&c, t), "b");
        c.update(app("rhythmbox", "b", false, t), t); assert_eq!(title(&c, t), "b"); // no one playing: the last one stays
        c.update(app("spotify", "a", true, t), t); assert_eq!(title(&c, t), "a");
        c.choose(Some("rhythmbox".into())); assert_eq!(title(&c, t), "b");
        c.choose(None); assert_eq!(title(&c, t), "a");
        assert_eq!(c.sources().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Spotify", "Rhythmbox"]);
    }
    #[test]
    fn browsers_do_not_beat_music() {
        let t = Instant::now(); let mut c = Core::default();
        c.update(app("spotify", "a", true, t), t);
        c.update(app("chrome", "video", true, t), t); assert_eq!(title(&c, t), "a");
        // choosing the browser by hand still works
        c.choose(Some("chrome".into())); assert_eq!(title(&c, t), "video"); c.choose(None);
        // an ordinary video never takes the platter in automatic, neither with paused music nor with nothing
        c.sent(Command::PlayPause, t); c.update(app("spotify", "a", false, t), t); assert_eq!(title(&c, t), "a");
        c.update(app("chrome", "video", false, t), t); c.update(app("chrome", "video", true, t), t); assert_eq!(title(&c, t), "a");
        let mut c = Core::default();
        c.update(app("chrome", "video", true, t), t); assert_eq!(title(&c, t), ""); assert!(c.held().is_none());
        // but YouTube Music in a tab (already classified with video=false) beats a paused app
        let mut c = Core::default();
        c.update(app("spotify", "a", false, t), t);
        let mut zen = app("F0DC299D809B9700", "musica", true, t); zen.video = false;
        c.update(zen, t); assert_eq!(title(&c, t), "musica");
    }
    #[test]
    fn closing_only_pauses() {
        let t = Instant::now(); let mut c = Core::default();
        c.update(app("spotify", "a", true, t), t);
        c.remove("spotify", t + s(5));
        let v = c.view(t + s(60));
        assert_eq!((v.playing, v.position_ms, v.app.as_str(), v.spotify, v.can_seek, c.closed()), (false, 15_000, "Spotify", true, false, true));
        assert_eq!(v.track.unwrap().title, "a");
        // only play opens; volume, skip and seek wake no one
        for x in [Command::Next, Command::Previous, Command::Volume(9), Command::Seek(1), Command::Shuffle(true)] { assert_eq!(c.sent(x, t), None); }
        assert_eq!(c.sent(Command::PlayPause, t), Some(Order::Wake { id: Some("spotify".into()), launch: "/spotify".into(), act: Act::Play }));
        assert!(!c.view(t).playing);
        // reopened still without a track: the saved one stays; then back to normal
        c.update(app("spotify", "", false, t), t); assert_eq!(title(&c, t), "a"); assert!(!c.closed());
        assert_eq!(c.sent(Command::PlayPause, t), Some(Order::Do { id: "spotify".into(), act: Act::Play }));
        c.update(app("spotify", "b", true, t), t); assert_eq!(title(&c, t), "b");
    }
    #[test]
    fn last_track_comes_back() {
        let t = Instant::now(); let mut h = app("spotify", "a", false, t); h.play.position_ms = 42_000;
        let mut c = Core::new(Some(h));
        assert_eq!((title(&c, t).as_str(), c.view(t + s(9)).position_ms), ("a", 42_000));
        c.update(app("chrome", "video", false, t), t); assert_eq!(title(&c, t), "a");
        c.choose(Some("rhythmbox".into())); assert_eq!((title(&c, t).as_str(), c.view(t).app.as_str()), ("", "Rhythmbox"));
        c.choose(None); c.update(app("rhythmbox", "b", true, t), t); assert_eq!(title(&c, t), "b");
    }
    #[test]
    fn optimistic() {
        let t = Instant::now(); let mut c = Core::default();
        c.update(app("spotify", "a", true, t), t);
        assert_eq!(c.sent(Command::PlayPause, t + s(1)), Some(Order::Do { id: "spotify".into(), act: Act::Pause }));
        // leitura atrasada, ainda tocando
        c.update(app("spotify", "a", true, t), t + s(1));
        let v = c.view(t + s(2)); assert_eq!((v.playing, position(&v, t + s(2))), (false, 11_000));
        // pressed again before the app responded: it means play, not pause
        assert_eq!(c.sent(Command::PlayPause, t + s(2)), Some(Order::Do { id: "spotify".into(), act: Act::Play }));
        assert_eq!(position(&c.view(t + s(3)), t + s(3)), 12_000);

        c.sent(Command::Seek(90_000), t + s(3)); c.sent(Command::Volume(80), t + s(3)); c.sent(Command::Shuffle(true), t + s(3)); c.sent(Command::Repeat(Repeat::One), t + s(3));
        c.update(app("spotify", "a", true, t), t + s(3));
        let v = c.view(t + s(4)); assert_eq!((position(&v, t + s(4)), v.volume, v.shuffle, v.repeat), (91_000, Some(80), Some(true), Some(Repeat::One)));
        assert_eq!(c.due(t + s(4)), Some(t + s(5)));
        // the app didn't obey: back to the truth
        let v = c.view(t + s(6)); assert_eq!((position(&v, t + s(6)), v.volume, v.shuffle), (16_000, Some(50), Some(false)));
        assert_eq!(c.due(t + s(6)), None);
    }
    #[test]
    fn next_track_brings_its_own_time() {
        let t = Instant::now(); let mut c = Core::default();
        c.update(app("spotify", "a", true, t), t);
        c.sent(Command::Next, t); assert_eq!(c.view(t).position_ms, 0);
        let mut b = app("spotify", "b", true, t); b.play.position_ms = 700; c.update(b, t);
        assert_eq!(c.view(t).position_ms, 700);
    }
    #[test]
    fn what_the_app_lacks() {
        let t = Instant::now(); let mut c = Core::default(); let mut a = app("spotify", "a", true, t);
        (a.play.volume, a.play.shuffle, a.play.repeat, a.play.can_seek) = (None, None, None, false);
        c.update(a, t);
        for x in [Command::Volume(1), Command::Shuffle(true), Command::Repeat(Repeat::All), Command::Seek(5)] { assert_eq!(c.sent(x, t), None); }
        let v = c.view(t); assert_eq!((v.volume, v.shuffle, v.repeat), (None, None, None));
    }
    #[test]
    fn play_uri_finds_the_right_app() {
        let t = Instant::now(); let mut c = Core::default(); let u = "spotify:album:abc";
        assert_eq!(c.sent(Command::Play(u.into()), t), Some(Order::Wake { id: None, launch: "".into(), act: Act::Uri(u.into()) }));
        assert_eq!(c.sent(Command::Play("calc.exe".into()), t), None);
        c.update(app("rhythmbox", "b", true, t), t); c.update(app("spotifast", "a", false, t), t);
        assert_eq!(c.sent(Command::Play(u.into()), t), Some(Order::Do { id: "spotifast".into(), act: Act::Uri(u.into()) }));
    }
    #[test]
    fn late_cover_is_kept() {
        let t = Instant::now(); let mut c = Core::default(); let mut a = app("spotify", "a", true, t);
        a.play.track.as_mut().unwrap().art = Art::Url("https://x/a".into()); c.update(a, t);
        c.update(app("spotify", "a", true, t), t); assert_eq!(c.view(t).track.unwrap().art, Art::Url("https://x/a".into()));
        c.update(app("spotify", "b", true, t), t); assert_eq!(c.view(t).track.unwrap().art, Art::None);
    }
    #[test]
    fn only_the_last_drag_counts() {
        let mut q = Default::default(); let d = |act| Order::Do { id: "x".into(), act };
        for n in 0..50 { queue(&mut q, d(Act::Volume(n))); queue(&mut q, d(Act::Seek(n as u64))); }
        assert_eq!(q, [d(Act::Volume(49)), d(Act::Seek(49))]);
        queue(&mut q, d(Act::Next)); queue(&mut q, d(Act::Seek(5))); queue(&mut q, d(Act::Next));
        assert_eq!(q.len(), 5);
    }
}
