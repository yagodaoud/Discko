//! Linux: MPRIS, the players' convention on D-Bus.
use crate::{apps, core::{Act, Reading}, worker::{Again, Change, Msg, System}};
use base::*;
use std::{collections::HashMap, os::unix::process::CommandExt, path::{Path, PathBuf}, process::Stdio, sync::mpsc::Sender, time::{Duration, Instant}};
use zbus::{Array, Connection, DynamicType, MatchRule, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, block_on, connection::Builder, export::{futures_core::Stream, serde::Serialize}, message::Type};

const BUS: &str = "org.freedesktop.DBus";
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PROPS: &str = "org.freedesktop.DBus.Properties";
type Dict = HashMap<String, OwnedVariant>;

struct App { id: String, /// Full D-Bus name and its owner, which signs the notices.
    bus: String, owner: String, title: String, entry: String, raise: bool, key: String, trackid: Option<OwnedObjectPath> }
pub struct Real { con: Connection, apps: Vec<App> }

fn connect() -> zbus::Result<Connection> { block_on(Builder::session().method_timeout(Duration::from_secs(2)).build()) }

impl System for Real {
    fn start(tx: Sender<Msg>) -> Option<Self> {
        let con = connect().ok()?;
        // listening happens on another thread and only wakes on a notice; asking and listening don't get in each other's way
        let (ready, wait) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("discko-dbus".into()).spawn(move || { let _ = block_on(listen(tx, ready)); }).ok()?;
        wait.recv_timeout(Duration::from_secs(5)).ok()?;
        Some(Self { con, apps: vec![] })
    }
    fn read(&mut self, m: &Msg, again: &mut Again) -> Vec<Change> {
        match m {
            Msg::List => {
                if self.list().is_none() { return vec![]; }
                let mut out = vec![Change::Only(self.apps.iter().map(|a| a.id.clone()).collect())];
                for i in 0..self.apps.len() { out.extend(self.app(i, again)); }
                out
            }
            Msg::App { id, .. } => self.apps.iter().position(|a| a.id == *id || a.owner == *id).and_then(|i| self.app(i, again)).into_iter().collect(),
            _ => vec![],
        }
    }
    fn act(&mut self, id: &str, act: &Act) {
        let Some(a) = self.apps.iter().find(|a| a.id == id) else { return };
        let _ = match act {
            Act::Play => self.call(a, PLAYER, "Play", &()),
            Act::Pause => self.call(a, PLAYER, "Pause", &()),
            Act::Next => self.call(a, PLAYER, "Next", &()),
            Act::Previous => self.call(a, PLAYER, "Previous", &()),
            Act::Seek(ms) => match &a.trackid { Some(t) => self.call(a, PLAYER, "SetPosition", &(t, *ms as i64 * 1000)), None => None },
            Act::Volume(v) => self.set(a, "Volume", (*v as f64 / 100.0).into()),
            Act::Shuffle(on) => self.set(a, "Shuffle", (*on).into()),
            Act::Repeat(m) => self.set(a, "LoopStatus", match m { Repeat::Off => "None", Repeat::All => "Playlist", Repeat::One => "Track" }.into()),
            Act::Uri(u) => self.call(a, PLAYER, "OpenUri", &(u.as_str(),)),
            Act::Open => { if !(a.raise && self.call(a, ROOT, "Raise", &()).is_some()) { open(&[&a.entry, &a.id]); } None }
        };
    }
    fn launch(&mut self, id: Option<&str>, launch: &str, _: &Act) {
        // not knowing which, whatever is installed that speaks `spotify:`
        let any = ["spotifast", "rocks.spotifast.Spotifast", "spotify", "com.spotify.Client", "spotify_spotify"];
        let id = id.unwrap_or_default();
        if !open(&[launch, id]) && (id.is_empty() || apps::about(id, "").spotify) { open(&any); }
    }
}

async fn listen(tx: Sender<Msg>, ready: Sender<()>) -> zbus::Result<()> {
    let con = Builder::session().build().await?;
    let signal = || MatchRule::builder().msg_type(Type::Signal);
    let rules = [
        signal().sender(BUS).interface(BUS).member("NameOwnerChanged").arg0ns(ROOT).build()?,
        signal().interface(PROPS).member("PropertiesChanged").path(PATH).build()?,
        signal().interface(PLAYER).member("Seeked").path(PATH).build()?,
    ];
    let mut streams = vec![];
    for r in rules { streams.push(MessageStream::for_match_rule(r, &con, None).await?); }
    let _ = ready.send(());
    loop {
        // the first one with news
        let m = std::future::poll_fn(|cx| {
            for s in &mut streams { if let std::task::Poll::Ready(m) = std::pin::Pin::new(s).poll_next(cx) { return std::task::Poll::Ready(m); } }
            std::task::Poll::Pending
        }).await;
        let Some(Ok(m)) = m else { let _ = tx.send(Msg::List); return Ok(()) };
        let h = m.header();
        let msg = if h.member().is_some_and(|m| m.as_str() == "NameOwnerChanged") { Msg::List } else { Msg::App { id: h.sender().map(|s| s.to_string()).unwrap_or_default(), full: true } };
        if tx.send(msg).is_err() { return Ok(()); }
    }
}

impl Real {
    fn call<B: Serialize + DynamicType>(&self, a: &App, interface: &str, method: &str, body: &B) -> Option<zbus::Message> {
        block_on(self.con.call_method(Some(a.bus.as_str()), PATH, Some(interface), method, body)).ok()
    }
    fn set(&self, a: &App, name: &str, v: Variant) -> Option<zbus::Message> { self.call(a, PROPS, "Set", &(PLAYER, name, v)) }
    fn all(&self, a: &App, interface: &str) -> Option<Dict> { self.call(a, PROPS, "GetAll", &(interface,))?.body().deserialize().ok() }

    fn list(&mut self) -> Option<()> {
        let ask = |method: &str, arg: Option<&str>| match arg { Some(x) => block_on(self.con.call_method(Some(BUS), "/org/freedesktop/DBus", Some(BUS), method, &(x,))), None => block_on(self.con.call_method(Some(BUS), "/org/freedesktop/DBus", Some(BUS), method, &())) }.ok();
        let mut names: Vec<String> = ask("ListNames", None)?.body().deserialize().ok()?;
        names.retain(|n| n.starts_with(PREFIX) && n != "org.mpris.MediaPlayer2.playerctld"); // this one only repeats the others
        names.sort();
        let mut old = std::mem::take(&mut self.apps);
        for bus in names {
            let Some(owner) = ask("GetNameOwner", Some(&bus)).and_then(|m| m.body().deserialize::<String>().ok()) else { continue };
            if let Some(i) = old.iter().position(|a| a.bus == bus && a.owner == owner) { self.apps.push(old.swap_remove(i)); continue; }
            // "firefox.instance_1_23" → "firefox": the number changes at every launch
            let full = &bus[PREFIX.len()..];
            let short = full.find(".instance").map_or(full, |i| &full[..i]);
            let id = if self.apps.iter().any(|a| a.id == short) { full } else { short }.to_string();
            let mut a = App { id, bus, owner, title: String::new(), entry: String::new(), raise: false, key: String::new(), trackid: None };
            if let Some(r) = self.all(&a, ROOT) { a.title = text(&r, "Identity"); a.entry = text(&r, "DesktopEntry"); a.raise = flag(&r, "CanRaise").unwrap_or(false); }
            if a.entry.is_empty() { a.entry = a.id.clone(); }
            self.apps.push(a);
        }
        Some(())
    }

    fn app(&mut self, i: usize, again: &mut Again) -> Option<Change> {
        let p = self.all(&self.apps[i], PLAYER)?;
        let at = Instant::now();
        let a = &mut self.apps[i];
        let about = apps::about(&a.id, &a.title);
        let meta: Dict = p.get("Metadata").and_then(|v| v.try_clone().ok()).and_then(|v| v.try_into().ok()).unwrap_or_default();
        let status = text(&p, "PlaybackStatus");
        let url = text(&meta, "xesam:url");
        let track = track(&meta);
        let browser_music = about.video && track.as_ref().is_some_and(|t| {
            let sq = match &t.art { Art::File(f) => std::fs::read(f).ok().and_then(|b| apps::art_is_square(&b)), _ => None };
            apps::is_browser_music(t, (!url.is_empty()).then_some(url.as_str()), sq, false, flag(&p, "CanGoNext").unwrap_or(false) && flag(&p, "CanGoPrevious").unwrap_or(false))
        });
        let video = about.video && !browser_music;
        let app_name = if browser_music && url.to_lowercase().contains("music.youtube.com") { "YouTube Music".into() } else { about.name };
        a.trackid = meta.get("mpris:trackid").and_then(path);
        let key = track.as_ref().map(|t| t.key.clone()).unwrap_or_default();
        // right after a change, many players still report the previous track's time and duration
        if key != a.key { a.key = key; for ms in [500, 1500] { again.push((Duration::from_millis(ms), Msg::App { id: a.id.clone(), full: true })); } }
        let control = flag(&p, "CanControl").unwrap_or(true);
        let play = Playback {
            playing: status == "Playing" && track.is_some(),
            position_ms: number(&p, "Position").unwrap_or(0).max(0) as u64 / 1000, at,
            volume: p.get("Volume").and_then(|v| f64::try_from(v).ok()).filter(|_| control).map(|v| (v.clamp(0.0, 1.0) * 100.0).round() as u8),
            shuffle: flag(&p, "Shuffle").filter(|_| control),
            repeat: p.contains_key("LoopStatus").then(|| match text(&p, "LoopStatus").as_str() { "Track" => Repeat::One, "Playlist" => Repeat::All, _ => Repeat::Off }).filter(|_| control),
            can_seek: control && flag(&p, "CanSeek").unwrap_or(false) && a.trackid.is_some() && track.as_ref().is_some_and(|t| t.duration_ms > 0),
            track, app: app_name, spotify: about.spotify,
        };
        Some(Change::Open(Reading { id: a.id.clone(), launch: a.entry.clone(), video, play }))
    }
}

fn text(d: &Dict, k: &str) -> String { d.get(k).and_then(|v| <&str>::try_from(v).ok()).unwrap_or_default().trim().to_string() }
fn flag(d: &Dict, k: &str) -> Option<bool> { d.get(k).and_then(|v| bool::try_from(v).ok()) }
/// Each player picks a number type for the duration.
fn number(d: &Dict, k: &str) -> Option<i64> {
    let v = d.get(k)?;
    i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|n| n as i64)).or_else(|| i32::try_from(v).ok().map(Into::into)).or_else(|| u32::try_from(v).ok().map(Into::into)).or_else(|| f64::try_from(v).ok().map(|n| n as i64))
}
fn list(d: &Dict, k: &str) -> String {
    let Some(v) = d.get(k) else { return String::new() };
    match <&Array>::try_from(v) { Ok(a) => a.iter().filter_map(|x| <&str>::try_from(x).ok()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "), Err(_) => text(d, k) }
}
fn path(v: &OwnedVariant) -> Option<OwnedObjectPath> {
    let p: ObjectPath = <&ObjectPath>::try_from(v).ok().cloned().or_else(|| <&str>::try_from(v).ok().and_then(|s| s.try_into().ok()))?;
    (p.as_str() != "/org/mpris/MediaPlayer2/TrackList/NoTrack").then(|| p.to_owned().into())
}

fn track(m: &Dict) -> Option<Track> {
    let title = text(m, "xesam:title");
    if title.is_empty() { return None; }
    let mut artist = list(m, "xesam:artist"); if artist.is_empty() { artist = list(m, "xesam:albumArtist"); }
    artist = apps::clean_artist(&artist);
    let album = text(m, "xesam:album");
    let id = m.get("mpris:trackid").and_then(|v| <&ObjectPath>::try_from(v).ok().map(|p| p.to_string()).or_else(|| <&str>::try_from(v).ok().map(Into::into))).unwrap_or_default();
    let key = apps::track_uri(&text(m, "xesam:url")).or_else(|| apps::track_uri(&id)).unwrap_or_else(|| [&*title, &artist, &album].join("\t"));
    Some(Track { key, title, artist, album, art: art(&text(m, "mpris:artUrl")), duration_ms: number(m, "mpris:length").unwrap_or(0).max(0) as u64 / 1000 })
}
fn art(u: &str) -> Art {
    if let Some(f) = u.strip_prefix("file://") { let f = PathBuf::from(decode(f.strip_prefix("localhost").unwrap_or(f))); return if f.is_absolute() { Art::File(f) } else { Art::None }; }
    if u.starts_with('/') { return Art::File(u.into()); }
    // old Spotify sent the address of a page that no longer exists; YouTube Music sometimes sends a small thumbnail
    let u = apps::upgrade_art_url(&u.replace("https://open.spotify.com/image/", "https://i.scdn.co/image/"));
    if u.starts_with("https://") { Art::Url(u) } else if let Some(r) = u.strip_prefix("http://") { Art::Url(format!("https://{r}")) } else { Art::None }
}
/// "%C3%A9" → "é".
fn decode(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) { (b'%', Some(x)) => { out.push(x); i += 3; } (c, _) => { out.push(c); i += 1; } }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Opens the first of these that has a shortcut installed.
fn open(names: &[&str]) -> bool {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let home = var("HOME").unwrap_or_default();
    let mut dirs = vec![var("XDG_DATA_HOME").unwrap_or_else(|| format!("{home}/.local/share"))];
    dirs.extend(var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into()).split(':').map(Into::into));
    dirs.extend([format!("{home}/.local/share/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into(), "/var/lib/snapd/desktop".into()]);
    for n in names.iter().map(|n| n.trim_end_matches(".desktop")).filter(|n| !n.is_empty() && !n.contains('/')) {
        let file = dirs.iter().map(|d| Path::new(d).join(format!("applications/{n}.desktop"))).find_map(|p| std::fs::read_to_string(p).ok());
        let Some(args) = file.and_then(|f| exec(&f)) else { continue };
        // the `&` detaches the app from Discko: closing one doesn't close the other
        let ok = std::process::Command::new("sh").args(["-c", "\"$@\" >/dev/null 2>&1 &", "sh"]).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).status();
        if ok.is_ok_and(|s| s.success()) { return true; }
    }
    false
}
/// The `Exec` line of a shortcut, in pieces and without the `%u`.
fn exec(file: &str) -> Option<Vec<String>> {
    let line = file.lines().skip_while(|l| l.trim() != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('[')).find_map(|l| l.strip_prefix("Exec").and_then(|r| r.trim_start().strip_prefix('=')))?;
    let (mut out, mut word, mut quoted, mut any) = (vec![], String::new(), false, false);
    let mut chars = line.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => { quoted = !quoted; any = true; }
            '\\' => word.extend(chars.next()),
            ' ' if !quoted => if any || !word.is_empty() { out.push(std::mem::take(&mut word)); any = false; },
            c => word.push(c),
        }
    }
    if any || !word.is_empty() { out.push(word); }
    let field = |w: &String| { let mut c = w.chars().peekable(); let mut hit = false; while let Some(x) = c.next() { if x == '%' { if c.peek() == Some(&'%') { c.next(); } else { hit = true; } } } hit };
    out.retain(|w| !field(w) && !w.starts_with("@@")); // "@@u" comes from flatpak
    let out: Vec<String> = out.into_iter().map(|w| w.replace("%%", "%")).collect();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts() {
        let e = |s: &str| exec(&format!("[Desktop Entry]\nName=x\nExec={s}\n[Desktop Action a]\nExec=nada\n")).unwrap();
        assert_eq!(e("spotify %U"), ["spotify"]);
        assert_eq!(e("spotify --uri=%u"), ["spotify"]);
        assert_eq!(e("\"/opt/Meu App/x\" --a \"\" b\\ c"), ["/opt/Meu App/x", "--a", "", "b c"]);
        assert_eq!(e("/usr/bin/flatpak run --file-forwarding com.spotify.Client @@u %U @@"), ["/usr/bin/flatpak", "run", "--file-forwarding", "com.spotify.Client"]);
    }
    #[test]
    fn covers() {
        assert_eq!(art("file:///tmp/capa%20do%20Jos%C3%A9.jpg"), Art::File("/tmp/capa do José.jpg".into()));
        assert_eq!(art("https://open.spotify.com/image/ab"), Art::Url("https://i.scdn.co/image/ab".into()));
        assert_eq!(art("http://x/y"), Art::Url("https://x/y".into()));
        for u in ["", "data:image/png;base64,xx", "file://rel"] { assert_eq!(art(u), Art::None); }
    }
}
