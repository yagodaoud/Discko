//! Synced lyrics from LRCLIB (open, no account): only the song's and the artist's names are sent.
//! The rules for choosing are the ones in Discko for Mac.
use crate::{Inner, disk, fake, pool::lock};
use base::*;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

#[derive(Default)]
pub struct Lyrics {
    kept: HashMap<String, (Load<Vec<Verse>>, Instant)>,
    order: Vec<String>,
}

impl Inner {
    pub fn lyrics(self: &Arc<Self>, t: &Track) -> Load<Vec<Verse>> {
        if t.title.is_empty() || (t.duration_ms == 0 && !self.cfg.fake) {
            return Load::Ready(vec![]); // without a duration the right recording can't be chosen
        }
        let cut = lock(&self.spot).dj;
        let key = format!("{}\n{}\n{}\n{}", t.title, t.artist, (t.duration_ms + 500) / 1000, cut as u8);
        let mut l = lock(&self.lyrics);
        if let Some((v, at)) = l.kept.get(&key) {
            // network failure: try again after a while
            if !matches!(v, Load::Failed(_)) || at.elapsed() < self.cfg.again {
                return v.clone();
            }
        }
        if l.kept.insert(key.clone(), (Load::Loading, Instant::now())).is_none() {
            l.order.push(key.clone());
            if l.order.len() > 20 {
                let old = l.order.remove(0);
                l.kept.remove(&old);
            }
        }
        drop(l);
        let (me, t) = (self.clone(), t.clone());
        self.net.run(move || {
            let got = me.find_lyrics(&t, cut, &key);
            if let Some(e) = lock(&me.lyrics).kept.get_mut(&key) {
                *e = (got, Instant::now());
            }
            (me.notify)();
        });
        Load::Loading
    }

    fn find_lyrics(self: &Arc<Self>, t: &Track, cut: bool, key: &str) -> Load<Vec<Verse>> {
        if self.cfg.fake {
            return Load::Ready(fake::verses(t.duration_ms));
        }
        let dir = self.cfg.cache_dir.join("letras");
        let path = dir.join(disk::name(key.as_bytes()));
        if let Some(v) = stored(&path) {
            return Load::Ready(v);
        }
        let title = plain(&t.title);
        let names: Vec<&str> = t.artist.split(", ").collect();
        let mut tries = vec![t.artist.as_str()];
        if names.len() > 1 {
            tries.extend(names.iter().take(3));
        }
        let seconds = t.duration_ms as f64 / 1000.0;
        let mut seen = Vec::new();
        let mut found = Vec::new();
        for artist in tries {
            let Some(rows) = self.lrclib(&title, artist) else {
                return Load::Failed("Não consegui buscar a letra.".into());
            };
            found = best(&rows, seconds, cut);
            if !found.is_empty() {
                break;
            }
            seen.push(rows);
        }
        // not found at the right duration: if it's the DJ playing it shortened, the full recording counts
        if found.is_empty() && !cut && self.playing_dj() {
            found = seen.iter().map(|r| best(r, seconds, true)).find(|v| !v.is_empty()).unwrap_or_default();
        }
        let body: String = found.iter().map(|v| format!("{}\t{}\n", v.at_ms, v.text)).collect();
        if disk::write(&path, body.as_bytes()).is_ok() {
            disk::prune(&dir, 4 << 20, 300);
        }
        Load::Ready(found)
    }

    /// `None`: the network failed.
    fn lrclib(&self, title: &str, artist: &str) -> Option<Vec<Value>> {
        let res = self
            .http
            .get(format!("{}/api/search", self.cfg.lrclib))
            .query("track_name", title)
            .query("artist_name", artist)
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .call()
            .ok()?;
        if res.status().as_u16() != 200 {
            return None;
        }
        let body = res.into_body().into_with_config().limit(4 << 20).read_to_vec().ok()?;
        serde_json::from_slice(&body).ok()
    }
}

/// Kept on disk. Empty file: there are no lyrics; good for two days.
fn stored(path: &std::path::Path) -> Option<Vec<Verse>> {
    let text = fs::read_to_string(path).ok()?;
    if text.is_empty() {
        let age = fs::metadata(path).ok()?.modified().ok()?;
        let fresh = SystemTime::now().duration_since(age).is_ok_and(|a| a < Duration::from_secs(2 * 86400));
        return fresh.then(Vec::new);
    }
    Some(
        text.lines()
            .filter_map(|l| {
                let (at, text) = l.split_once('\t')?;
                Some(Verse { at_ms: at.parse().ok()?, text: text.into() })
            })
            .collect(),
    )
}

/// The recording with the closest duration: another version would be out of time.
/// The DJ plays shortened songs (`cut`): then the full recording counts, at the most common duration.
pub fn best(rows: &[Value], seconds: f64, cut: bool) -> Vec<Verse> {
    let same = close(rows, seconds);
    if !cut || !same.is_empty() {
        return same;
    }
    let mut votes: HashMap<u64, usize> = HashMap::new();
    for r in rows {
        if let Some(d) = r["duration"].as_f64()
            && d - seconds > 3.0
            && d - seconds < 60.0
            && r["syncedLyrics"].is_string()
        {
            *votes.entry(d.round() as u64).or_default() += 1;
        }
    }
    votes
        .into_iter()
        .max_by_key(|&(d, n)| (n, std::cmp::Reverse(d)))
        .map(|(d, _)| close(rows, d as f64))
        .unwrap_or_default()
}

fn close(rows: &[Value], seconds: f64) -> Vec<Verse> {
    rows.iter()
        .filter_map(|r| {
            let off = (r["duration"].as_f64()? - seconds).abs();
            let v = parse(r["syncedLyrics"].as_str()?);
            (off <= 3.0 && v.len() > 2).then_some((off, v))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
        .unwrap_or_default()
}

/// `[mm:ss.xx] line` (a line may have several times).
pub fn parse(lrc: &str) -> Vec<Verse> {
    let stamp = |s: &str| -> Option<(u64, usize)> {
        let lead = s.len() - s.trim_start().len();
        let inner = s[lead..].strip_prefix('[')?;
        let end = inner.find(']')?;
        let (m, sec) = inner[..end].split_once(':')?;
        Some((time(m, sec)?, lead + end + 2))
    };
    let mut out = Vec::new();
    for line in lrc.lines() {
        let mut rest = line;
        let mut at = Vec::new();
        while let Some((ms, used)) = stamp(rest) {
            at.push(ms);
            rest = &rest[used..];
        }
        if at.is_empty() {
            continue;
        }
        let text: String = untag(rest).trim().chars().take(160).collect();
        out.extend(at.into_iter().map(|at_ms| Verse { at_ms, text: text.clone() }));
    }
    out.sort_by_key(|v| v.at_ms);
    out
}
fn time(m: &str, sec: &str) -> Option<u64> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (whole, frac) = sec.split_once('.').map_or((sec, None), |(a, b)| (a, Some(b)));
    if !digits(m) || !digits(whole) || frac.is_some_and(|f| !digits(f)) || m.len() > 4 {
        return None;
    }
    Some(((m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?) * 1000.0).round() as u64)
}
/// Strips the per-word time marks: `<00:12.34>`.
fn untag(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        let tail = &rest[i + 1..];
        let tag = tail.find('>').filter(|&e| tail[..e].split_once(':').is_some_and(|(m, s)| time(m, s).is_some()));
        match tag {
            Some(e) => {
                out.push_str(&rest[..i]);
                rest = &tail[e + 1..];
            }
            None => {
                out.push_str(&rest[..=i]);
                rest = tail;
            }
        }
    }
    out + rest
}

/// Where a word from the list begins, with a word end right after it.
fn word(s: &str, words: &[&str], anywhere: bool) -> bool {
    let ends = |i: usize| s[i..].chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '_');
    words.iter().any(|w| {
        if anywhere {
            s.match_indices(w).any(|(i, _)| ends(i + w.len()))
        } else {
            s.starts_with(w) && ends(w.len())
        }
    })
}

/// "Song - Remastered 2011 (feat. Someone)" → "Song"
pub fn plain(title: &str) -> String {
    let mut t = title.to_string();
    const EXTRA: &[&str] = &["feat", "ft", "with", "remaster", "remastered", "live", "deluxe", "bonus", "from"];
    let mut from = 0;
    while let Some(i) = t[from..].find(['(', '[']).map(|i| i + from) {
        let before = t[..i].trim_end().len();
        let low = t[i + 1..].to_ascii_lowercase();
        match t[i + 1..].find([')', ']']) {
            Some(end) if before < i && word(&low, EXTRA, false) => {
                t.replace_range(before..i + 1 + end + 1, "");
                from = before;
            }
            _ => from = i + 1,
        }
    }
    const TAIL: &[&str] = &["remaster", "remastered", "live", "version", "edit", "mix", "mono", "stereo", "from"];
    for (i, _) in t.match_indices('-') {
        let before = t[..i].trim_end().len();
        let after = &t[i + 1..];
        if before == i || !after.starts_with(char::is_whitespace) {
            continue;
        }
        let part = after.split('-').next().unwrap_or_default().to_ascii_lowercase();
        if word(&part, TAIL, true) {
            t.truncate(before);
            break;
        }
    }
    if t.is_empty() { title.into() } else { t }
}
