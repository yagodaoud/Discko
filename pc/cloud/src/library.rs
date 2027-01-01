//! Queue, playlists, tracks, search and the requests that act on the music.
use crate::{
    Inner, Login, fake,
    pool::lock,
    spotify::{Fail, Method},
};
use base::*;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

pub const DJ: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";
/// Huge lists stop around here.
const MOST: usize = 300;
const FRESH: Duration = Duration::from_secs(300);
/// How to read a row of each kind of list.
type Row = fn(&Value) -> Option<Item>;

/// A list already requested: what there is, when it came and whether a request is under way.
#[derive(Default)]
pub struct Slot {
    data: Load<Vec<Item>>,
    at: Option<Instant>,
    busy: bool,
    /// The last request failed: try again sooner.
    bad: bool,
}
impl Slot {
    fn need(&mut self, ttl: Duration, again: Duration) -> bool {
        let ttl = if self.bad { again } else { ttl };
        let need = !self.busy && self.at.is_none_or(|t| t.elapsed() > ttl);
        self.busy |= need;
        need
    }
    /// A failure doesn't erase what was already there.
    fn end(&mut self, r: Result<Vec<Item>, String>) {
        self.busy = false;
        self.at = Some(Instant::now());
        self.bad = r.is_err();
        match r {
            Ok(v) => self.data = Load::Ready(v),
            Err(e) if !matches!(self.data, Load::Ready(_)) => self.data = Load::Failed(e),
            Err(_) => {}
        }
    }
}

impl Slot {
    /// Fake queue: if the one that started is first in the queue, it steps out and goes to the end.
    pub fn advance(&mut self, title: &str) {
        if let Load::Ready(q) = &mut self.data
            && q.first().is_some_and(|i| i.title == title)
        {
            q.rotate_left(1);
        }
    }
}

/// On the way to a song further down the queue.
#[derive(Default)]
pub struct Jump {
    pub active: bool,
    turn: u64,
    left: usize,
    path: Vec<Item>,
    sent: Option<Instant>,
    stuck: Option<(String, Instant)>,
    retried: bool,
}

pub struct Spot {
    pub on: bool,
    /// Changes at every new account or disconnection: an old answer is thrown away.
    pub epoch: u64,
    pub attempt: u64,
    pub login: Login,
    pub access: String,
    pub until: Instant,
    pub refresh: Option<String>,
    pub renew_failed: Option<Instant>,
    pub pause: Option<Instant>,
    /// Last failure of something the person asked for, for the screen to show once.
    pub notice: Option<String>,
    pub dj: bool,
    /// Title the player shows now.
    pub title: String,
    pub queue: Slot,
    queue_turn: u64,
    playlists: Slot,
    tracks: HashMap<String, Slot>,
    opened: Vec<String>,
    wanted: String,
    typed: u64,
    found: Vec<(String, Instant, Result<Vec<Item>, String>)>,
    pub jump: Jump,
}
impl Default for Spot {
    fn default() -> Self {
        Self {
            on: false,
            epoch: 0,
            attempt: 0,
            login: Login::Off,
            access: String::new(),
            until: Instant::now(),
            refresh: None,
            renew_failed: None,
            pause: None,
            notice: None,
            dj: false,
            title: String::new(),
            queue: Slot::default(),
            queue_turn: 0,
            playlists: Slot::default(),
            tracks: HashMap::new(),
            opened: Vec::new(),
            wanted: String::new(),
            typed: 0,
            found: Vec::new(),
            jump: Jump::default(),
        }
    }
}
impl Spot {
    pub fn retell(&mut self) {
        self.playlists = Slot::default();
        self.tracks.clear();
        self.opened.clear();
    }
    /// Erases everything that belongs to the account.
    pub fn forget(&mut self) {
        self.on = false;
        self.epoch += 1;
        self.access.clear();
        self.refresh = None;
        self.renew_failed = None;
        self.pause = None;
        self.queue = Slot::default();
        self.queue_turn += 1;
        self.playlists = Slot::default();
        self.tracks.clear();
        self.opened.clear();
        self.wanted.clear();
        self.typed += 1;
        self.found.clear();
        self.jump = Jump { turn: self.jump.turn + 1, ..Default::default() };
    }
}

/// `spotify:track:abc` → `track`
fn kind(uri: &str) -> &str {
    uri.split(':').nth(1).unwrap_or_default()
}

/// A row from how Spotify describes a song, album, artist, playlist or podcast.
pub fn item(r: &Value) -> Option<Item> {
    let uri = r["uri"].as_str()?;
    let name = r["name"].as_str().filter(|n| !n.is_empty())?;
    let album = &r["album"];
    let pics = if r["images"].is_array() { &r["images"] } else { &album["images"] };
    let pics = pics.as_array().map(Vec::as_slice).unwrap_or_default();
    let wide = |i: &&Value| i["width"].as_u64().unwrap_or(0);
    let art = pics
        .iter()
        .filter(|i| wide(i) >= 300)
        .min_by_key(wide)
        .or_else(|| pics.iter().rev().max_by_key(wide))
        .and_then(|i| i["url"].as_str())
        .filter(|u| u.starts_with("https://"))
        .map_or(Art::None, |u| Art::Url(u.into()));
    let who: Vec<&str> = r["artists"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect()).unwrap_or_default();
    let who = who.join(", ");
    let (kind, subtitle) = match kind(uri) {
        "playlist" => (
            Kind::Playlist,
            match r["items"]["total"].as_u64().or_else(|| r["tracks"]["total"].as_u64()) {
                Some(0) => String::new(),
                Some(1) => tr("1 música").into(),
                Some(n) => tr1("{} músicas", n),
                None => "Playlist".into(),
            },
        ),
        "artist" => (Kind::Artist, tr("Artista").into()),
        "show" => (Kind::Playlist, r["publisher"].as_str().unwrap_or("Podcast").into()),
        "album" => (Kind::Album, tr1("Álbum · {}", who)),
        _ => (Kind::Track, who),
    };
    Some(Item {
        uri: uri.into(),
        title: name.into(),
        subtitle,
        album: album["name"].as_str().unwrap_or(name).into(),
        art,
        kind,
        duration_ms: r["duration_ms"].as_u64().unwrap_or(0),
    })
}

/// The song inside a playlist row.
fn inside(x: &Value) -> &Value {
    if x["item"].is_object() { &x["item"] } else if x["track"].is_object() { &x["track"] } else { x }
}

fn off() -> Load<Vec<Item>> {
    Load::Failed(Fail::Off.phrase().into())
}

enum Page {
    Fail(Fail),
    /// Someone else's playlist comes without its songs.
    Hidden,
}

impl Inner {
    /// Requests the pages one by one, until the end, until `MOST` or until `each` says enough.
    fn pages(self: &Arc<Self>, path: &str, size: usize, mut each: impl FnMut(&[Value]) -> bool) -> Result<(), Page> {
        let mut from = 0;
        loop {
            let (limit, offset) = (size.to_string(), from.to_string());
            let j = self.call(Method::Get, path, &[("limit", &limit), ("offset", &offset)], None).map_err(Page::Fail)?;
            let list = j["items"].as_array().ok_or(Page::Hidden)?;
            let list = &list[..list.len().min(MOST - from)];
            from += list.len();
            if !each(list) || list.is_empty() || j["next"].as_str().is_none() || from >= MOST {
                return Ok(());
            }
        }
    }

    /// Fills a list page by page; the first one already shows.
    fn fill(self: &Arc<Self>, epoch: u64, path: &str, size: usize, row: Row, slot: impl Fn(&mut Spot) -> Option<&mut Slot>, refused: impl Fn(Page) -> String) {
        let mut all = Vec::new();
        let done = self.pages(path, size, |page| {
            all.extend(page.iter().filter_map(row));
            let mut s = lock(&self.spot);
            if s.epoch != epoch {
                return false;
            }
            if let Some(slot) = slot(&mut s)
                && slot.at.is_none()
            {
                slot.data = Load::Ready(all.clone());
                drop(s);
                (self.notify)();
            }
            true
        });
        let mut s = lock(&self.spot);
        if s.epoch != epoch {
            return;
        }
        if let Some(slot) = slot(&mut s) {
            match done {
                Ok(()) => slot.end(Ok(all)),
                // stopped midway: keep what came, and try again shortly
                Err(e) => slot.end(Err(refused(e))),
            }
        }
        drop(s);
        (self.notify)();
    }

    pub fn playlists(self: &Arc<Self>) -> Load<Vec<Item>> {
        if self.cfg.fake {
            return if lock(&self.spot).on { Load::Ready(fake::playlists()) } else { off() };
        }
        let reads = self.reads_playlists();
        let mut s = lock(&self.spot);
        if !s.on {
            return off();
        }
        if s.playlists.need(FRESH, self.cfg.again) {
            let (me, epoch) = (self.clone(), s.epoch);
            self.net.run(move || {
                me.fill(epoch, "/me/playlists", 50, item, |s| Some(&mut s.playlists), |p| match p {
                    Page::Fail(Fail::Status(403)) if !reads => "Conecte de novo para ver suas playlists.".into(),
                    Page::Fail(f) => f.phrase().into(),
                    Page::Hidden => "O Spotify não devolveu suas playlists.".into(),
                })
            });
        }
        s.playlists.data.clone()
    }

    /// Old logins didn't ask to read private playlists.
    fn reads_playlists(&self) -> bool {
        self.store.pref("escopo").unwrap_or_default().contains("playlist-read-private")
    }

    /// Path, page size and how to read each row.
    fn source(uri: &str) -> Option<(String, usize, Row)> {
        let p: Vec<&str> = uri.split(':').collect();
        let [_, kind, id] = p[..] else { return None };
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let row: Row = item;
        match kind {
            "playlist" => Some((format!("/playlists/{id}/items"), 100, |x| item(inside(x)))),
            "album" => Some((format!("/albums/{id}/tracks"), 50, row)),
            "artist" => Some((format!("/artists/{id}/albums"), 10, row)),
            _ => None,
        }
    }

    pub fn tracks(self: &Arc<Self>, uri: &str) -> Load<Vec<Item>> {
        if self.cfg.fake {
            return if lock(&self.spot).on { Load::Ready(fake::tracks(uri)) } else { off() };
        }
        let reads = self.reads_playlists();
        let mut s = lock(&self.spot);
        if !s.on {
            return off();
        }
        let Some((path, size, row)) = Self::source(uri) else {
            return Load::Failed("Não dá para abrir isso aqui.".into());
        };
        if !s.tracks.contains_key(uri) {
            s.opened.push(uri.into());
            if s.opened.len() > 16 {
                let old = s.opened.remove(0);
                s.tracks.remove(&old);
            }
        }
        let epoch = s.epoch;
        let slot = s.tracks.entry(uri.into()).or_default();
        if slot.need(FRESH, self.cfg.again) {
            let (me, uri) = (self.clone(), uri.to_string());
            self.net.run(move || {
                let playlist = kind(&uri) == "playlist";
                let hidden = "O Spotify não deixa ver as músicas desta playlist.";
                me.fill(epoch, &path, size, row, |s| s.tracks.get_mut(&uri), |p| match p {
                    Page::Hidden => hidden.into(),
                    Page::Fail(Fail::Status(403 | 404)) if playlist && !reads => "Conecte de novo para ver suas playlists.".into(),
                    Page::Fail(Fail::Status(403 | 404)) if playlist => hidden.into(),
                    Page::Fail(f) => f.phrase().into(),
                });
            });
        }
        slot.data.clone()
    }

    pub fn search(self: &Arc<Self>, q: &str) -> Load<Vec<Item>> {
        let q: String = q.trim().chars().take(200).collect();
        let mut s = lock(&self.spot);
        if !s.on {
            return off();
        }
        if self.cfg.fake {
            return Load::Ready(fake::search(&q));
        }
        let new = s.wanted != q;
        if new {
            s.wanted = q.clone();
            s.typed += 1;
        }
        if q.is_empty() {
            return Load::Ready(vec![]);
        }
        let kept = s.found.iter().position(|f| f.0 == q);
        if let Some(i) = kept {
            let (_, at, r) = &s.found[i];
            // failure: ask again on more typing or after a while
            if r.is_ok() || (!new && at.elapsed() < self.cfg.again) {
                return r.clone().map_or_else(Load::Failed, Load::Ready);
            }
            let _ = s.found.remove(i);
        }
        if new || kept.is_some() {
            s.typed += 1;
            let (me, typed) = (self.clone(), s.typed);
            // waits for the person to stop typing
            self.net.after(self.cfg.debounce, move || me.run_search(q, typed));
        }
        Load::Loading
    }

    fn run_search(self: Arc<Self>, q: String, typed: u64) {
        let epoch = {
            let s = lock(&self.spot);
            if s.typed != typed {
                return;
            }
            s.epoch
        };
        const KINDS: [&str; 4] = ["track", "artist", "album", "playlist"];
        let got = self
            .call(Method::Get, "/search", &[("q", &q), ("type", &KINDS.join(",")), ("limit", "5")], None)
            .map(|j| {
                KINDS
                    .iter()
                    .flat_map(|k| j[format!("{k}s")]["items"].as_array().cloned().unwrap_or_default())
                    .filter_map(|x| item(&x))
                    .collect()
            })
            .map_err(|f| f.phrase().to_string());
        let mut s = lock(&self.spot);
        if s.epoch != epoch {
            return;
        }
        // an old answer is kept under what was asked; the screen only looks at what it wants now
        s.found.retain(|f| f.0 != q);
        s.found.push((q, Instant::now(), got));
        if s.found.len() > 20 {
            let _ = s.found.remove(0);
        }
        drop(s);
        (self.notify)();
    }

    pub fn queue(self: &Arc<Self>) -> Load<Vec<Item>> {
        let mut s = lock(&self.spot);
        if !s.on {
            return off();
        }
        if !self.cfg.fake && !s.jump.active && s.queue.need(Duration::MAX, self.cfg.again) {
            let (me, turn) = (self.clone(), s.queue_turn);
            self.net.run(move || me.read_queue(turn, 2));
        }
        if self.cfg.fake && s.queue.at.is_none() {
            s.queue.end(Ok(fake::queue()));
        }
        s.queue.data.clone()
    }

    /// The song changed: reads the queue again shortly (the old one stays on screen until then).
    pub fn refresh_queue(self: &Arc<Self>) {
        let mut s = lock(&self.spot);
        if !s.on || s.jump.active || self.cfg.fake {
            return;
        }
        s.queue_turn += 1;
        s.queue.busy = true;
        let (me, turn) = (self.clone(), s.queue_turn);
        self.net.after(self.cfg.settle, move || me.read_queue(turn, 2));
    }

    fn read_queue(self: Arc<Self>, turn: u64, tries: u8) {
        if lock(&self.spot).queue_turn != turn {
            return;
        }
        let got = self.call(Method::Get, "/me/player/queue", &[], None);
        let mut s = lock(&self.spot);
        if s.queue_turn != turn {
            return;
        }
        let got = got.map(|j| {
            let now = j["currently_playing"]["name"].as_str().unwrap_or_default().to_lowercase();
            let rows: Vec<Item> = j["queue"].as_array().map(|q| q.iter().filter_map(item).collect()).unwrap_or_default();
            (now, rows)
        });
        match got {
            // Spotify takes a moment to learn about the song change
            Ok((now, _)) if tries > 0 && !s.title.is_empty() && now != s.title.to_lowercase() => {
                let me = self.clone();
                self.net.after(self.cfg.retry, move || me.read_queue(turn, tries - 1));
                return;
            }
            Ok((_, rows)) => s.queue.end(Ok(rows)),
            Err(f) => s.queue.end(Err(f.phrase().into())),
        }
        drop(s);
        (self.notify)();
    }

    fn fail(&self, f: Fail) {
        lock(&self.spot).notice = Some(f.player_phrase().into());
        (self.notify)();
    }

    pub fn play(self: &Arc<Self>, uri: &str, context: &str) {
        self.cancel_jump();
        if self.cfg.fake || !lock(&self.spot).on || uri.is_empty() {
            return;
        }
        let track = matches!(kind(uri), "track" | "episode");
        let alone = json!({ "uris": [uri] });
        let body = match context {
            "" if track => alone.clone(),
            "" => json!({ "context_uri": uri }),
            c if c == uri => json!({ "context_uri": c }),
            c if track && matches!(kind(c), "playlist" | "album") => json!({ "context_uri": c, "offset": { "uri": uri } }),
            _ => alone.clone(),
        };
        let me = self.clone();
        self.net.run(move || {
            let mut done = me.call(Method::Put, "/me/player/play", &[], Some(&body));
            // the list wasn't accepted: at least the song plays
            if matches!(done, Err(Fail::Status(_))) && track && body["context_uri"].is_string() {
                done = me.call(Method::Put, "/me/player/play", &[], Some(&alone));
            }
            match done {
                Ok(_) => me.refresh_queue(),
                Err(f) => me.fail(f),
            }
        });
    }

    pub fn enqueue(self: &Arc<Self>, uri: &str) {
        let uri = uri.to_string();
        let mut s = lock(&self.spot);
        if !s.on {
            return;
        }
        if self.cfg.fake {
            if let Some(i) = fake::find(&uri) {
                if s.queue.at.is_none() {
                    s.queue.end(Ok(fake::queue()));
                }
                if let Load::Ready(q) = &mut s.queue.data {
                    q.insert(0, i);
                }
            }
            drop(s);
            return (self.notify)();
        }
        let me = self.clone();
        self.net.run(move || match me.call(Method::Post, "/me/player/queue", &[("uri", &uri)], None) {
            Ok(_) => me.refresh_queue(),
            Err(f) => me.fail(f),
        });
    }

    /// Goes to song `n` (0 is the next) of the queue last read.
    pub fn play_from_queue(self: &Arc<Self>, n: usize) {
        let mut s = lock(&self.spot);
        let Load::Ready(q) = &mut s.queue.data else { return };
        if n >= q.len() {
            return;
        }
        let rows: Vec<Item> = q.drain(..=n).collect();
        if self.cfg.fake {
            q.extend(rows);
            drop(s);
            return (self.notify)();
        }
        s.queue_turn += 1; // a reading already on its way no longer counts
        s.queue.busy = false;
        let j = &mut s.jump;
        j.left += rows.len();
        j.retried = false;
        j.stuck = None;
        if j.active {
            j.path.extend(rows); // what was already under way carries on to the new one
        } else {
            j.active = true;
            j.turn += 1;
            j.left = rows.len();
            j.path = rows;
            let (me, turn) = (self.clone(), j.turn);
            self.net.run(move || me.jump_start(turn));
        }
        drop(s);
        (self.notify)();
    }

    pub fn jumping(&self) -> Option<Item> {
        let s = lock(&self.spot);
        s.jump.active.then(|| s.jump.path.last().cloned()).flatten()
    }
    pub fn cancel_jump(self: &Arc<Self>) {
        let turn = {
            let s = lock(&self.spot);
            if !s.jump.active {
                return;
            }
            s.jump.turn
        };
        self.jump_end(turn);
    }

    fn jump_start(self: Arc<Self>, turn: u64) {
        let rows = {
            let s = lock(&self.spot);
            if s.jump.turn != turn {
                return;
            }
            s.jump.path.clone()
        };
        if rows.len() > 1 && self.go_direct(turn, &rows) {
            let mut s = lock(&self.spot);
            if s.jump.turn != turn {
                return;
            }
            // whoever clicked another one on the way still has the rest
            s.jump.left = s.jump.left.saturating_sub(rows.len());
            s.jump.sent = Some(Instant::now());
        }
        self.jump_step(turn);
    }

    /// Only goes straight there if the current list has exactly these songs, in this order, right after the current one;
    /// otherwise it would lose what the person queued.
    fn go_direct(self: &Arc<Self>, turn: u64, rows: &[Item]) -> bool {
        let Ok(state) = self.call(Method::Get, "/me/player", &[], None) else { return false };
        let context = state["context"]["uri"].as_str().unwrap_or_default();
        let now = state["item"]["uri"].as_str().unwrap_or_default();
        if now.is_empty() || context == DJ || state["shuffle_state"] != false || !matches!(kind(context), "playlist" | "album") {
            return false;
        }
        let Some((path, size, _)) = Self::source(context) else { return false };
        let n = rows.len();
        let mut list: Vec<String> = Vec::new();
        let mut at = None;
        let _ = self.pages(&path, size, |page| {
            list.extend(page.iter().map(|x| inside(x)["uri"].as_str().unwrap_or_default().to_string()));
            at = (n..list.len()).find(|&i| list[i - n] == now && list[i - n + 1..=i].iter().zip(rows).all(|(a, b)| *a == b.uri));
            at.is_none()
        });
        let Some(at) = at else { return false };
        let target = &list[at];
        // song repeated in the list: point by place
        let offset = if list.iter().position(|u| u == target) == Some(at) { json!({ "uri": target }) } else { json!({ "position": at }) };
        if lock(&self.spot).jump.turn != turn {
            return false;
        }
        let body = json!({ "context_uri": context, "offset": offset });
        self.call(Method::Put, "/me/player/play", &[], Some(&body)).is_ok()
    }

    /// Advances one, waits a little (any less and the music app drops some), and then the next.
    fn jump_step(self: Arc<Self>, turn: u64) {
        {
            let mut s = lock(&self.spot);
            if s.jump.turn != turn {
                return;
            }
            if s.jump.left == 0 {
                let me = self.clone();
                return self.net.after(self.cfg.check, move || me.jump_check(turn));
            }
            s.jump.left -= 1;
        }
        if let Err(f) = self.call(Method::Post, "/me/player/next", &[], None) {
            self.jump_end(turn);
            return self.fail(f);
        }
        lock(&self.spot).jump.sent = Some(Instant::now());
        let me = self.clone();
        self.net.after(self.cfg.gap, move || me.jump_step(turn));
    }

    /// Got there? Stopped early: make up what was missing, once.
    fn jump_check(self: Arc<Self>, turn: u64) {
        {
            let s = lock(&self.spot);
            if s.jump.turn != turn {
                return;
            }
            if s.jump.left > 0 {
                drop(s);
                return self.jump_step(turn);
            }
        }
        let Ok(j) = self.call(Method::Get, "/me/player/queue", &[], None) else { return self.jump_end(turn) };
        let now = &j["currently_playing"];
        let (uri, name) = (now["uri"].as_str().unwrap_or_default(), now["name"].as_str().unwrap_or_default());
        let same = |i: &Item| i.uri == uri || i.title == name;
        let mut s = lock(&self.spot);
        let jump = &mut s.jump;
        if jump.turn != turn || jump.left > 0 {
            drop(s);
            return self.jump_step(turn);
        }
        let waited = jump.sent.is_none_or(|t| t.elapsed() > self.cfg.check * 4);
        if jump.path.last().is_some_and(same) || waited {
            drop(s);
            return self.jump_end(turn);
        }
        // only makes it up if it really stopped (the same wrong song in two looks)
        if jump.stuck.as_ref().is_some_and(|(u, t)| u == uri && t.elapsed() >= self.cfg.check * 9 / 10) {
            if !jump.retried
                && let Some(at) = jump.path.iter().rposition(same)
            {
                jump.retried = true;
                jump.left = jump.path.len() - 1 - at;
                jump.stuck = None;
                drop(s);
                return self.jump_step(turn);
            }
        } else if jump.stuck.as_ref().is_none_or(|(u, _)| u != uri) {
            jump.stuck = Some((uri.into(), Instant::now()));
        }
        drop(s);
        let me = self.clone();
        self.net.after(self.cfg.check, move || me.jump_check(turn));
    }

    fn jump_end(self: &Arc<Self>, turn: u64) {
        {
            let mut s = lock(&self.spot);
            if s.jump.turn != turn {
                return;
            }
            s.jump = Jump { turn: turn + 1, ..Default::default() };
        }
        self.refresh_queue();
        (self.notify)();
    }

    /// The DJ plays shortened songs.
    pub fn playing_dj(self: &Arc<Self>) -> bool {
        lock(&self.spot).on && self.call(Method::Get, "/me/player", &[], None).is_ok_and(|j| j["context"]["uri"] == DJ)
    }
}
