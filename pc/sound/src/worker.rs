//! The thread that listens to the system. Sleeps until a notice arrives; only sets a time when something has a deadline.
use crate::{core::{self, Act, Core, Order, Reading}, keep};
use base::*;
use std::{collections::VecDeque, path::PathBuf, sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc::{Receiver, RecvTimeoutError, Sender}}, time::{Duration, Instant}};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub enum Msg {
    /// Some app opened or closed.
    List,
    /// News in an app; `full`: the track may have changed.
    App { id: String, full: bool },
    /// Some app's volume changed; `scan`: a sound output appeared or vanished. Windows only: on Linux the volume comes with the rest.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    Volume { scan: bool },
    Command,
    Quit,
}
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub enum Change { Open(Reading), /// Only these are still open.
    Only(Vec<String>) }
/// Look again shortly.
pub type Again = Vec<(Duration, Msg)>;

/// What changes from one system to the other. Lives on the sound thread.
pub trait System: Sized {
    fn start(tx: Sender<Msg>) -> Option<Self>;
    fn read(&mut self, m: &Msg, again: &mut Again) -> Vec<Change>;
    fn act(&mut self, id: &str, act: &Act);
    /// Opens a closed app. Empty `id`: any that speaks `spotify:`.
    fn launch(&mut self, id: Option<&str>, launch: &str, act: &Act);
    /// The app opened but hasn't shown up in the system yet: ask it directly, if there is a way.
    fn nudge(&mut self, _id: Option<&str>, _act: &Act) {}
}

#[derive(Clone)]
pub struct Shared(Arc<(Mutex<Core>, Mutex<VecDeque<Order>>)>);
impl Shared {
    pub fn new(held: Option<Reading>) -> Self { Self(Arc::new((Mutex::new(Core::new(held)), Mutex::default()))) }
    pub fn core(&self) -> MutexGuard<'_, Core> { self.0.0.lock().unwrap_or_else(PoisonError::into_inner) }
    fn orders(&self) -> MutexGuard<'_, VecDeque<Order>> { self.0.1.lock().unwrap_or_else(PoisonError::into_inner) }
    pub fn command(&self, c: Command, now: Instant) {
        // with both locks, the order of the queue is the order in which the person sent things
        let mut core = self.core();
        if let Some(o) = core.sent(c, now) { core::queue(&mut self.orders(), o); }
    }
}

/// An app just opening in order to play.
struct Waking { id: Option<String>, act: Act, seen: bool, next: Instant, until: Instant }
/// Before `core::HOLD`, so the truth has already been read when it starts to count.
const CONFIRM: Duration = Duration::from_millis(1400);
const STEP: Duration = Duration::from_secs(2);

pub fn run<S: System>(shared: Shared, tx: Sender<Msg>, rx: Receiver<Msg>, notify: Notify, folder: Option<PathBuf>) {
    let mut system = loop {
        if let Some(s) = S::start(tx.clone()) { break s; }
        // without the system's media service (happens right after the computer turns on)
        let retry = Instant::now() + Duration::from_secs(30);
        while let Some(left) = retry.checked_duration_since(Instant::now()) { match rx.recv_timeout(left) { Ok(Msg::Quit) => return, Err(RecvTimeoutError::Disconnected) => return, _ => {} } }
    };
    let mut later: Vec<(Instant, Msg)> = vec![];
    let mut confirm: Vec<(Instant, String)> = vec![];
    let mut waking: Option<Waking> = None;
    let mut shown = shared.core().view(Instant::now());
    let mut saved = Saved::new(folder, &shared.core());
    let mut inbox = vec![Msg::List];
    loop {
        let mut again = Again::new();
        for m in std::mem::take(&mut inbox) {
            if m == Msg::Quit { saved.write(&shared.core(), true); return; }
            if m == Msg::Command { continue; }
            let changes = system.read(&m, &mut again);
            let (mut core, now) = (shared.core(), Instant::now());
            for c in changes { match c { Change::Open(r) => core.update(r, now), Change::Only(ids) => core.only(&ids, now) } }
        }
        loop {
            let Some(o) = shared.orders().pop_front() else { break };
            match o {
                Order::Do { id, act } => {
                    if act != Act::Open { waking = None; }
                    system.act(&id, &act);
                    // checks a little before the promise expires, even if the app reports nothing
                    if act != Act::Open { confirm.retain(|c| c.1 != id); confirm.push((Instant::now() + CONFIRM, id)); }
                }
                Order::Wake { id, launch, act } => {
                    system.launch(id.as_deref(), &launch, &act);
                    let now = Instant::now();
                    waking = (act != Act::Open).then(|| Waking { id, act, seen: false, next: now + STEP, until: now + Duration::from_secs(20) });
                }
            }
        }
        let now = Instant::now();
        waking = waking.take().and_then(|w| wake(w, &mut system, &shared, now));
        for (d, m) in again { if m == Msg::List { later.retain(|x| x.1 != m); } later.push((now + d, m)); }

        let (view, due) = { let core = shared.core(); saved.write(&core, false); (core.view(now), core.due(now)) };
        if differs(&shown, &view, now) { notify(); }
        shown = view;

        // sleeps until the next notice; whatever arrives together becomes a single reading
        let next = later.iter().map(|x| x.0).chain(confirm.iter().map(|x| x.0)).chain(due).chain(waking.as_ref().map(|w| w.next)).min();
        let first = match next {
            Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) { Ok(m) => Some(m), Err(RecvTimeoutError::Timeout) => None, Err(_) => return },
            None => match rx.recv() { Ok(m) => Some(m), Err(_) => return },
        };
        let now = Instant::now();
        let (ready, wait): (Vec<_>, Vec<_>) = later.into_iter().partition(|x| x.0 <= now);
        later = wait;
        let ripe: Vec<_> = confirm.extract_if(.., |c| c.0 <= now).map(|(_, id)| Msg::App { id, full: true }).collect();
        inbox = tidy(ready.into_iter().map(|x| x.1).chain(ripe).chain(first).chain(rx.try_iter()));
    }
}

/// Removes duplicates: ten notices from the same app are one reading.
fn tidy(all: impl Iterator<Item = Msg>) -> Vec<Msg> {
    let mut out: Vec<Msg> = vec![];
    for m in all {
        let twin = out.iter_mut().find(|o| match (&**o, &m) { (Msg::App { id: a, .. }, Msg::App { id: b, .. }) => a == b, (Msg::Volume { .. }, Msg::Volume { .. }) => true, (a, b) => *a == *b });
        match (twin, m) {
            (Some(Msg::App { full, .. }), Msg::App { full: f, .. }) => *full |= f,
            (Some(Msg::Volume { scan }), Msg::Volume { scan: s }) => *scan |= s,
            (Some(_), _) => {}
            (None, m) => out.push(m),
        }
    }
    out
}

fn wake<S: System>(mut w: Waking, system: &mut S, shared: &Shared, now: Instant) -> Option<Waking> {
    let open = { let c = shared.core(); match &w.id { Some(id) => c.reading(id).cloned(), None => c.find_spotify().cloned() } };
    if w.act == Act::Play && open.as_ref().is_some_and(|r| r.play.playing) || now > w.until { return None; }
    // it showed up: an instant for it to settle before the request
    if open.is_some() && !w.seen { (w.seen, w.next) = (true, now + Duration::from_millis(700)); }
    if now < w.next { return Some(w); }
    w.next = now + STEP;
    match (&open, &w.act) {
        // an address is requested only once; play can be repeated without harm
        (Some(r), Act::Uri(_)) => { system.act(&r.id, &w.act); return None; }
        (Some(r), _) => system.act(&r.id, &w.act),
        (None, _) => system.nudge(w.id.as_deref(), &w.act),
    }
    Some(w)
}

/// Is it worth redrawing? Time running on its own doesn't count.
fn differs(a: &Playback, b: &Playback, now: Instant) -> bool {
    a.track != b.track || a.playing != b.playing || a.volume != b.volume || a.shuffle != b.shuffle || a.repeat != b.repeat || a.can_seek != b.can_seek || a.app != b.app
        || core::position(a, now).abs_diff(core::position(b, now)) > 300
}

/// What is already in the file.
struct Saved { folder: Option<PathBuf>, key: String, art: Art, playing: bool, position: u64 }
impl Saved {
    fn new(folder: Option<PathBuf>, core: &Core) -> Self {
        let mut s = Self { folder, key: String::new(), art: Art::None, playing: false, position: 0 };
        if let Some(r) = core.held() { s.note(r); }
        s
    }
    fn note(&mut self, r: &Reading) { if let Some(t) = &r.play.track { (self.key, self.art, self.playing, self.position) = (t.key.clone(), t.art.clone(), r.play.playing, r.play.position_ms); } }
    /// Writes when the track or cover changes, when it stops, and on quitting.
    fn write(&mut self, core: &Core, leaving: bool) {
        let (Some(dir), Some(r)) = (&self.folder, core.held()) else { return };
        let Some(t) = &r.play.track else { return };
        let (art, moved) = (t.art != self.art, !r.play.playing && r.play.position_ms != self.position);
        if t.key == self.key && !art && r.play.playing == self.playing && !moved && !(leaving && r.play.playing) { return; }
        let _ = keep::save(dir, r, core::position(&r.play, Instant::now()), art);
        self.note(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn many_notices_one_read() {
        let app = |id: &str, full| Msg::App { id: id.into(), full };
        assert_eq!(tidy([app("a", false), Msg::List, app("b", false), app("a", true), Msg::List, Msg::Volume { scan: false }, Msg::Volume { scan: true }].into_iter()),
            [app("a", true), Msg::List, app("b", false), Msg::Volume { scan: true }]);
    }
}
