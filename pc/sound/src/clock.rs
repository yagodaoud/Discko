//! Position of the music on Windows. The system only says "it was at X at instant Y", and not every app reports pausing,
//! resuming or changing tracks: without care, the needle jumps.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Line { /// Changes when the app publishes a new position.
    pub stamp: i64, pub pos: u64, pub at: Instant }

#[derive(Clone, Debug)]
pub struct Clock { key: String, playing: bool, stamp: i64, sent: u64, pos: u64, at: Instant, since: Instant }
impl Clock {
    pub fn new(key: &str, playing: bool, l: Line, now: Instant) -> Self {
        Self { key: key.into(), playing, stamp: l.stamp, sent: l.pos, pos: l.pos, at: if playing { l.at } else { now }, since: l.at }
    }
    fn position(&self, now: Instant) -> u64 { self.pos + if self.playing { now.saturating_duration_since(self.at).as_millis() as u64 } else { 0 } }
    /// Returns the position and its instant.
    pub fn read(&mut self, key: &str, playing: bool, l: Line, now: Instant) -> (u64, Instant) {
        let (pos, changed) = (self.position(now), key != self.key);
        let news = l.stamp != self.stamp || l.pos != self.sent;
        if playing != self.playing || changed { self.since = now; }
        if changed && !news {
            // the time still belongs to the previous track
            (self.pos, self.at) = (0, now);
        } else if news {
            // playing: time only runs from when it started playing, even if the notice dates from before the pause
            (self.pos, self.at) = (l.pos, if playing { l.at.max(self.since.checked_sub(Duration::from_millis(500)).unwrap_or(self.since)) } else { now });
        } else {
            (self.pos, self.at) = (pos, now);
        }
        (self.key, self.playing, self.stamp, self.sent) = (key.into(), playing, l.stamp, l.pos);
        (self.pos, self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(n: u64) -> Duration { Duration::from_secs(n) }
    #[test]
    fn silent_pause_and_resume() {
        let t = Instant::now(); let l = Line { stamp: 1, pos: 10_000, at: t };
        let mut c = Clock::new("a", true, l, t);
        assert_eq!(c.read("a", false, l, t + s(5)).0, 15_000); // paused without publishing a position
        assert_eq!(c.read("a", true, l, t + s(65)), (15_000, t + s(65))); // the pause doesn't count
        assert_eq!(c.read("a", true, l, t + s(70)).0, 20_000);
    }
    #[test]
    fn next_track_does_not_inherit_the_time() {
        let t = Instant::now(); let l = Line { stamp: 1, pos: 180_000, at: t };
        let mut c = Clock::new("a", true, l, t);
        assert_eq!(c.read("b", true, l, t + s(5)), (0, t + s(5)));
        let l = Line { stamp: 2, pos: 300, at: t + s(5) };
        assert_eq!(c.read("b", true, l, t + s(6)).0, 300);
    }
    #[test]
    fn stale_time_after_resume() {
        // resumed, and the app repeats the position with a time from before the pause
        let t = Instant::now(); let mut c = Clock::new("a", false, Line { stamp: 1, pos: 40_000, at: t }, t);
        let (p, at) = c.read("a", true, Line { stamp: 2, pos: 40_000, at: t + s(1) }, t + s(60));
        assert_eq!(p, 40_000); assert!(at >= t + s(59));
    }
    #[test]
    fn opening_in_the_middle() {
        // Discko has just opened and the position was published 30 s ago
        let t = Instant::now(); let l = Line { stamp: 1, pos: 10_000, at: t };
        let mut c = Clock::new("a", true, l, t + s(30));
        assert_eq!(c.read("a", true, l, t + s(31)).0, 41_000);
    }
}
