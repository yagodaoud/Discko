//! Cover on Windows: arrives after the title, and sometimes is still the previous track's.
use base::Art;
use std::{sync::Arc, time::{Duration, Instant}};

#[derive(Debug, PartialEq)]
pub enum Verdict { Done, Again(Duration) }
#[derive(Default)]
pub struct Cover { key: String, album: String, since: Option<Instant>, tries: usize, last: Option<(String, Arc<[u8]>)>, pub art: Art }
/// New looks while the cover doesn't come.
const TRIES: [u64; 4] = [250, 600, 1500, 3000];

impl Cover {
    /// Is the image worth reading? Only with a new track, a missing cover, or right after the change.
    pub fn wants(&self, key: &str, now: Instant) -> bool {
        self.key != key || self.art == Art::None || self.since.is_some_and(|s| now.saturating_duration_since(s) < Duration::from_secs(6))
    }
    pub fn got(&mut self, key: &str, album: &str, img: Option<Arc<[u8]>>, now: Instant) -> Verdict {
        if self.key != key {
            // the image on show becomes "the previous track's"
            if let Art::Bytes(b) = std::mem::take(&mut self.art) { self.last = Some((std::mem::take(&mut self.album), b)); }
            (self.key, self.album, self.since, self.tries) = (key.into(), album.into(), Some(now), 0);
        }
        let more = TRIES.get(self.tries).map(|ms| Duration::from_millis(*ms));
        let old = img.as_ref().is_some_and(|b| self.last.as_ref().is_some_and(|(a, l)| l == b && (*a != self.album || a.is_empty())));
        match (img, more) {
            // same as the previous one, but from another album: wait a little before believing it
            (Some(_), Some(d)) if old => { self.tries += 1; if self.art == Art::None { Verdict::Again(d) } else { Verdict::Done } }
            (Some(b), _) => { if self.art != Art::Bytes(b.clone()) { self.art = Art::Bytes(b); } Verdict::Done }
            (None, Some(d)) if self.art == Art::None => { self.tries += 1; Verdict::Again(d) }
            _ => Verdict::Done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(n: u8) -> Option<Arc<[u8]>> { Some(vec![n; 4].into()) }
    fn art(n: u8) -> Art { Art::Bytes(b(n).unwrap()) }
    #[test]
    fn late_and_previous() {
        let t = Instant::now(); let mut c = Cover::default();
        assert!(c.wants("a", t)); assert_eq!(c.got("a", "A", b(1), t), Verdict::Done); assert_eq!(c.art, art(1));
        assert!(!c.wants("a", t + Duration::from_secs(9)));
        // new track still with the old cover, then with none, then the right one
        assert!(matches!(c.got("b", "B", b(1), t), Verdict::Again(_))); assert_eq!(c.art, Art::None);
        assert!(matches!(c.got("b", "B", None, t), Verdict::Again(_)));
        assert_eq!(c.got("b", "B", b(2), t), Verdict::Done); assert_eq!(c.art, art(2));
        // a late notice doesn't bring the old one back
        c.got("b", "B", b(1), t); assert_eq!(c.art, art(2));
    }
    #[test]
    fn same_album_same_cover() {
        let t = Instant::now(); let mut c = Cover::default(); c.got("a", "A", b(1), t);
        assert_eq!(c.got("b", "A", b(1), t), Verdict::Done); assert_eq!(c.art, art(1));
    }
    #[test]
    fn gives_up_waiting() {
        // compilations repeat the cover across albums: after the attempts, that's really it
        let t = Instant::now(); let mut c = Cover::default(); c.got("a", "A", b(1), t);
        for _ in TRIES { assert!(matches!(c.got("b", "B", b(1), t), Verdict::Again(_))); }
        assert_eq!(c.got("b", "B", b(1), t), Verdict::Done); assert_eq!(c.art, art(1));
        for _ in TRIES { c.got("c", "C", None, t); }
        assert_eq!(c.got("c", "C", None, t), Verdict::Done); assert_eq!(c.art, Art::None);
    }
}
