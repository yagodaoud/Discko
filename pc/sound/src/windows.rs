//! Windows: the system's media controls (SMTC), the same as in the sound panel.
use crate::{apps::{self, Raw}, audio::Audio, clock::{Clock, Line}, core::{Act, Reading}, cover::{Cover, Verdict}, process, worker::{Again, Change, Msg, System}};
use base::*;
use std::{io::Read, os::windows::process::CommandExt, sync::{Arc, mpsc::{Sender, channel}}, time::{Duration, Instant, SystemTime}};
use windows::{
    Foundation::TypedEventHandler,
    Media::{Control::*, MediaPlaybackAutoRepeatMode as Mode},
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    core::{Interface, Result, RuntimeType},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};
use GlobalSystemMediaTransportControlsSession as Session;
use GlobalSystemMediaTransportControlsSessionManager as Manager;

/// Waits for an answer from Windows, but not forever: a stuck app can't take Discko down with it.
fn wait<T: RuntimeType + 'static>(op: Result<IAsyncOperation<T>>) -> Option<T> {
    let (op, (tx, rx)) = (op.ok()?, channel());
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| { let _ = tx.send(()); Ok(()) })).ok()?;
    rx.recv_timeout(Duration::from_secs(2)).ok()?;
    op.GetResults().ok()
}

struct App { id: String, session: Session, tokens: [i64; 3], launch: String, track: Option<Track>, clock: Option<Clock>, cover: Cover, raw: Option<Raw>, volume: Volume, start_ms: u64 }
/// Paused for a while, the app lets go of the sound output and its volume vanishes from Windows: the last one counts, and what
/// the person chooses meanwhile is applied when it returns.
#[derive(Clone, Copy, Default)]
struct Volume { last: Option<u8>, owed: Option<u8> }
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

pub struct Real { tx: Sender<Msg>, manager: Manager, audio: Option<Audio>, apps: Vec<App> }

impl System for Real {
    fn start(tx: Sender<Msg>) -> Option<Self> {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let manager = wait(Manager::RequestAsync())?;
        let t = tx.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Msg::List); Ok(()) })).ok()?;
        Some(Self { audio: Audio::new(tx.clone()).ok(), tx, manager, apps: vec![] })
    }
    fn read(&mut self, m: &Msg, again: &mut Again) -> Vec<Change> {
        match m {
            Msg::List => {
                if self.list().is_err() { return vec![]; }
                let mut out = vec![Change::Only(self.apps.iter().map(|a| a.id.clone()).collect())];
                for i in 0..self.apps.len() { out.extend(self.app(i, true, again)); }
                out
            }
            Msg::App { id, full } => self.apps.iter().position(|a| a.id == *id).and_then(|i| self.app(i, *full, again)).into_iter().collect(),
            Msg::Volume { scan } => {
                if *scan && let Some(a) = &mut self.audio { a.scan(); }
                (0..self.apps.len()).filter_map(|i| self.app(i, false, again)).collect()
            }
            _ => vec![],
        }
    }
    fn act(&mut self, id: &str, act: &Act) {
        let app = self.apps.iter().find(|a| a.id == id);
        if fast(id) {
            // what Spotifast doesn't offer through Windows, its command line does
            let args: Option<Vec<String>> = match act {
                Act::Volume(v) => Some(vec!["volume".into(), v.to_string()]),
                Act::Shuffle(on) => Some(vec!["shuffle".into(), if *on { "on" } else { "off" }.into()]),
                Act::Repeat(m) => Some(vec!["repeat".into(), match m { Repeat::Off => "off", Repeat::All => "context", Repeat::One => "track" }.into()]),
                Act::Uri(u) => Some(vec!["play-uri".into(), u.clone()]),
                Act::Open => Some(vec!["show".into()]),
                _ => None,
            };
            if let Some(args) = args { if let Some(a) = app { spotifast(&a.launch, &args); } return; }
        }
        match act {
            Act::Volume(v) => {
                let done = self.audio.as_ref().is_some_and(|a| a.set(id, *v));
                if let Some(a) = self.apps.iter_mut().find(|a| a.id == id) { a.volume = Volume { last: Some(*v), owed: (!done).then_some(*v) }; }
                return;
            }
            Act::Uri(u) => { let exe = app.map(|a| a.launch.clone()).unwrap_or_default(); uri(&exe, u); return; }
            // in the tray there is no window: opening it again makes the app show the one that already exists
            Act::Open => { if !process::front(id) && let Some(a) = app { process::start(&a.launch, "", false); } return; }
            _ => {}
        }
        let Some(a) = app else { return };
        let s = &a.session;
        let _: Option<bool> = match act {
            Act::Play => wait(s.TryPlayAsync()),
            Act::Pause => wait(s.TryPauseAsync()),
            Act::Next => wait(s.TrySkipNextAsync()),
            Act::Previous => wait(s.TrySkipPreviousAsync()),
            Act::Seek(ms) => wait(s.TryChangePlaybackPositionAsync((*ms + a.start_ms) as i64 * 10_000)),
            Act::Shuffle(on) => wait(s.TryChangeShuffleActiveAsync(*on)),
            Act::Repeat(m) => wait(s.TryChangeAutoRepeatModeAsync(match m { Repeat::Off => Mode::None, Repeat::All => Mode::List, Repeat::One => Mode::Track })),
            _ => None,
        };
    }
    fn launch(&mut self, id: Option<&str>, launch: &str, act: &Act) {
        let id = id.unwrap_or_default();
        // already open, just not showing in the media controls
        let open = (!id.is_empty()).then(|| process::find(id)).filter(|p| !p.is_empty());
        let known = if !launch.is_empty() { launch.to_string() } else { open.as_ref().and_then(|p| process::path(p[0])).unwrap_or_else(|| id.to_string()) };
        match act {
            Act::Uri(u) if !fast(id) => uri(&known, u),
            Act::Open if open.is_some() && process::front(id) => {}
            Act::Play | Act::Uri(_) if open.is_some() => self.nudge(Some(id), act),
            _ => if !process::start(&known, "", *act != Act::Open) && (id.is_empty() || apps::about(id, "").spotify) { process::start("spotify:", "", *act != Act::Open); },
        }
    }
    fn nudge(&mut self, id: Option<&str>, act: &Act) {
        let Some(id) = id else { return };
        if !fast(id) { if *act == Act::Play { process::press_play(id); } return; }
        let Some(exe) = process::find(id).first().and_then(|p| process::path(*p)) else { return };
        match act { Act::Play => { spotifast(&exe, &["play".into()]); } Act::Uri(u) => { spotifast(&exe, &["play-uri".into(), u.clone()]); } _ => {} }
    }
}

impl Real {
    fn list(&mut self) -> Result<()> {
        let mut old = std::mem::take(&mut self.apps);
        for s in self.manager.GetSessions()? {
            let Ok(id) = s.SourceAppUserModelId().map(|h| h.to_string_lossy()) else { continue };
            // two windows of the same app: the first one counts, which is the most recent
            if id.is_empty() || self.apps.iter().any(|a| a.id == id) { continue; }
            let tell = |full: bool| { let (t, id) = (self.tx.clone(), id.clone()); move || { let _ = t.send(Msg::App { id: id.clone(), full }); } };
            let (a, b, c) = (tell(true), tell(true), tell(false));
            let tokens = [
                s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { a(); Ok(()) }))?,
                s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { b(); Ok(()) }))?,
                s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { c(); Ok(()) }))?,
            ];
            // the list changes when any app opens: what was already known about this one still counts
            let was = old.iter().position(|o| o.id == id).map(|i| old.swap_remove(i));
            let launch = was.as_ref().map(|w| w.launch.clone()).unwrap_or_else(|| if id.contains('!') { id.clone() } else { process::find(&id).first().and_then(|p| process::path(*p)).unwrap_or_else(|| id.clone()) });
            let (track, clock, cover, raw, volume, start_ms) = was.map(|mut w| (w.track.take(), w.clock.take(), std::mem::take(&mut w.cover), w.raw.take(), w.volume, w.start_ms)).unwrap_or_default();
            self.apps.push(App { id, session: s, tokens, launch, track, clock, cover, raw, volume, start_ms });
        }
        Ok(())
    }

    fn app(&mut self, i: usize, full: bool, again: &mut Again) -> Option<Change> {
        let a = &mut self.apps[i];
        if let Some(audio) = &self.audio && let Some(v) = audio.volume(&a.id) {
            if let Some(v) = a.volume.owed.take() { audio.set(&a.id, v); a.volume.last = Some(v); } else { a.volume.last = Some(v); }
        }
        let about = apps::about(&a.id, "");
        let ms = |t: Result<windows::Foundation::TimeSpan>| t.map_or(0, |t| (t.duration / 10_000).max(0) as u64);
        let time = a.session.GetTimelineProperties().ok();
        let start = time.as_ref().map_or(0, |t| ms(t.StartTime()));
        a.start_ms = start;
        let end = time.as_ref().map_or(0, |t| ms(t.EndTime()).saturating_sub(start));
        // the duration changed: it's another track, and the title notice comes right behind
        let full = full || a.track.as_ref().is_none_or(|t| t.duration_ms != end);
        if full && let Some(p) = wait(a.session.TryGetMediaPropertiesAsync()) {
            let text = |h: Result<windows::core::HSTRING>| h.map(|h| h.to_string_lossy().trim().to_string()).unwrap_or_default();
            let (title, mut artist, album) = (text(p.Title()), text(p.Artist()), text(p.AlbumTitle()));
            if artist.is_empty() { artist = text(p.AlbumArtist()); }
            artist = apps::clean_artist(&artist);
            if title.is_empty() { a.track = None; } else {
                let key = [&*title, &artist, &album].join("\t");
                if a.cover.wants(&key, Instant::now()) {
                    let verdict = a.cover.got(&key, &album, p.Thumbnail().ok().and_then(|t| bytes(&t)), Instant::now());
                    if let Verdict::Again(d) = verdict { again.push((d, Msg::App { id: a.id.clone(), full: true })); }
                }
                let mut art = a.cover.art.clone();
                if fast(&a.id) {
                    a.raw = spotifast(&a.launch, &["now-playing".into(), "--raw".into()]).and_then(|l| apps::spotifast(&l));
                    if let Some(u) = a.raw.as_ref().filter(|r| r.title.trim() == title).and_then(|r| r.art.clone()) { art = Art::Url(u); }
                }
                a.track = Some(Track { key, title, artist, album, art, duration_ms: 0 });
            }
        }
        // the app closed in the middle of the reading: the list notice comes next
        let info = a.session.GetPlaybackInfo().ok()?;
        let playing = info.PlaybackStatus().ok()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        let can = info.Controls().ok();
        // A browser tab playing YouTube Music (square 1:1 cover, album or active YouTube Music window with the track's title) counts as music
        let browser_music = about.video && a.track.as_ref().is_some_and(|t| {
            let sq = match &t.art { Art::Bytes(b) => apps::art_is_square(b), _ => None };
            let ytm_win = sq != Some(true) && process::has_ytm_window(&a.id, &t.title);
            let skips = can.as_ref().is_some_and(|c| c.IsNextEnabled().unwrap_or(false) && c.IsPreviousEnabled().unwrap_or(false));
            apps::is_browser_music(t, None, sq, ytm_win, skips)
        });
        let video = if browser_music { false } else { about.video || info.PlaybackType().and_then(|t| t.Value()).is_ok_and(|t| t == windows::Media::MediaPlaybackType::Video) };
        let (mut position_ms, mut at) = (0, Instant::now());
        if let (Some(t), Some(track)) = (time, &mut a.track) {
            track.duration_ms = end;
            let stamp = t.LastUpdatedTime().map_or(0, |d| d.universal_time);
            let line = Line { stamp, pos: ms(t.Position()).saturating_sub(start), at: instant(stamp, at) };
            (position_ms, at) = match &mut a.clock { Some(c) => c.read(&track.key, playing, line, at), None => { let mut c = Clock::new(&track.key, playing, line, at); let r = c.read(&track.key, playing, line, at); a.clock = Some(c); r } };
        }
        let on = |f: fn(&GlobalSystemMediaTransportControlsSessionPlaybackControls) -> Result<bool>| can.as_ref().is_some_and(|c| f(c).unwrap_or(false));
        let raw = a.raw.as_ref();
        let play = Playback {
            playing, position_ms, at,
            volume: raw.and_then(|r| r.volume).or(a.volume.last),
            shuffle: raw.and_then(|r| r.shuffle).or_else(|| on(|c| c.IsShuffleEnabled()).then(|| info.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false))),
            repeat: raw.and_then(|r| r.repeat).or_else(|| on(|c| c.IsRepeatEnabled()).then(|| match info.AutoRepeatMode().and_then(|v| v.Value()) { Ok(Mode::List) => Repeat::All, Ok(Mode::Track) => Repeat::One, _ => Repeat::Off })),
            can_seek: on(|c| c.IsPlaybackPositionEnabled()) && a.track.as_ref().is_some_and(|t| t.duration_ms > 0),
            track: a.track.clone(), app: about.name, spotify: about.spotify,
        };
        Some(Change::Open(Reading { id: a.id.clone(), launch: a.launch.clone(), video, play }))
    }
}

/// Windows time (in 100 ns steps, since 1601) on Rust's clock. With no usable time, now counts.
fn instant(stamp: i64, now: Instant) -> Instant {
    let unix = stamp - 116_444_736_000_000_000;
    if unix <= 0 { return now; }
    let then = SystemTime::UNIX_EPOCH + Duration::from_nanos(unix as u64 * 100);
    SystemTime::now().duration_since(then).ok().filter(|d| *d < Duration::from_secs(6 * 3600)).and_then(|d| now.checked_sub(d)).unwrap_or(now)
}

fn bytes(r: &IRandomAccessStreamReference) -> Option<Arc<[u8]>> {
    let s = wait(r.OpenReadAsync())?;
    let n = s.Size().ok().filter(|n| (1..12_000_000).contains(n))? as u32;
    let d = DataReader::CreateDataReader(&s).ok()?;
    let n = wait(d.LoadAsync(n).and_then(|o| o.cast::<IAsyncOperation<u32>>()))?;
    let mut b = vec![0; n as usize];
    d.ReadBytes(&mut b).ok()?;
    let _ = d.Close();
    (n > 0).then(|| b.into())
}

fn fast(id: &str) -> bool { apps::stem(id).eq_ignore_ascii_case("spotifast") }
/// Spotifast's command line: talks to the copy already open.
fn spotifast(exe: &str, args: &[String]) -> Option<String> {
    use std::process::{Command, Stdio};
    let mut p = Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().ok()?; // no black window
    let (tx, rx) = channel(); let mut out = p.stdout.take()?;
    std::thread::spawn(move || { let mut s = String::new(); let _ = out.read_to_string(&mut s); let _ = tx.send(s); });
    let r = rx.recv_timeout(Duration::from_secs(3)).ok();
    if r.is_none() { let _ = p.kill(); }
    let _ = p.wait();
    r
}
/// Opens an address in Spotify. Through its own program, because Windows' `spotify:` may belong to Spotifast.
fn uri(exe: &str, u: &str) {
    if !apps::is_uri(u) { return; }
    if exe.to_lowercase().ends_with("\\spotify.exe") && process::start(exe, &format!("--protocol-uri=\"{u}\""), true) { return; }
    process::start(u, "", true);
}
