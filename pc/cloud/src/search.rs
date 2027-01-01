//! A better cover for what plays in the browser: Chrome and Edge hand over a 150 px thumbnail, sometimes nothing.
//! No account or cookies: only the song's and the artist's names are sent. The rules are the ones in Discko for Mac.
use crate::{Inner, pool::lock};
use base::*;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone)]
enum Hit { Looking, Found(Option<String>), Failed(Instant) }
#[derive(Default)]
pub struct Search {
    kept: HashMap<String, Hit>,
    order: Vec<String>,
}

impl Inner {
    pub fn web_cover(self: &Arc<Self>, t: &Track, max: u32) -> Option<Pixels> {
        if self.cfg.fake || plain(&t.title).is_empty() || plain(&t.artist).is_empty() {
            return None;
        }
        let key = format!("{}\n{}", t.title, t.artist);
        {
            let mut s = lock(&self.search);
            match s.kept.get(&key) {
                Some(Hit::Looking) => return None,
                Some(Hit::Failed(at)) if at.elapsed() < self.cfg.again => return None,
                Some(Hit::Found(u)) => {
                    let u = u.clone();
                    drop(s);
                    return u.and_then(|u| self.cover(&Art::Url(u), max));
                }
                _ => {}
            }
            if s.kept.insert(key.clone(), Hit::Looking).is_none() {
                s.order.push(key.clone());
                if s.order.len() > 50 {
                    let old = s.order.remove(0);
                    s.kept.remove(&old);
                }
            }
        }
        let (me, t) = (self.clone(), t.clone());
        self.net.run(move || {
            let hit = me.search_cover(&t).map_or(Hit::Failed(Instant::now()), Hit::Found);
            if let Some(h) = lock(&me.search).kept.get_mut(&key) {
                *h = hit;
            }
            (me.notify)();
        });
        None
    }

    /// `None`: the network failed on both searches.
    fn search_cover(&self, t: &Track) -> Option<Option<String>> {
        let body = json!({
            "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20261201.01.00", "hl": "en"}},
            "query": format!("{} {}", t.title, t.artist),
        });
        let first = self
            .http
            .post(format!("{}/youtubei/v1/search?prettyPrint=false", self.cfg.ytm))
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .config()
            .timeout_global(Some(Duration::from_secs(8)))
            .build()
            .send(body.to_string())
            .ok()
            .and_then(read);
        if let Some(u) = first.as_ref().and_then(|v| in_youtube(v, &t.title, &t.artist)) {
            return Some(Some(u));
        }
        let name = if t.album.is_empty() { &t.title } else { &t.album };
        let second = self
            .http
            .get(format!("{}/search", self.cfg.itunes))
            .query("term", format!("{} {name}", t.artist))
            .query("entity", "song")
            .query("limit", "1")
            .config()
            .timeout_global(Some(Duration::from_secs(8)))
            .build()
            .call()
            .ok()
            .and_then(read);
        match (&first, &second) {
            (None, None) => None,
            _ => Some(second.as_ref().and_then(|v| in_itunes(v, &t.artist))),
        }
    }
}

fn read(res: ureq::http::Response<ureq::Body>) -> Option<Value> {
    if res.status().as_u16() != 200 {
        return None;
    }
    let body = res.into_body().into_with_config().limit(4 << 20).read_to_vec().ok()?;
    serde_json::from_slice(&body).ok()
}

fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The cover of the track with the same name and artist. An album cover beats a video thumbnail.
pub fn in_youtube(root: &Value, title: &str, artist: &str) -> Option<String> {
    let (want, who) = (plain(title), plain(artist));
    if want.is_empty() || who.is_empty() {
        return None;
    }
    let mut hits = Vec::new();
    walk(root, &mut |item, name, under| {
        if plain(name) != want || !plain(under).contains(&who) {
            return;
        }
        let list = item["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"].as_array();
        if let Some(u) = list.and_then(|l| l.last()).and_then(|t| t["url"].as_str()).filter(|u| u.starts_with("https://")) {
            hits.push(u.to_string());
        }
    });
    let album = |u: &&String| u.contains("googleusercontent.com/");
    let u = hits.iter().find(album).or(hits.first())?;
    // the 120 px thumbnail also exists at 544 px
    Some(match u.rsplit_once('=') {
        Some((head, _)) if album(&u) => format!("{head}=w544-h544-l90-rj"),
        _ => u.clone(),
    })
}

fn walk(v: &Value, see: &mut impl FnMut(&Value, &str, &str)) {
    let text = |v: &Value| -> String { v["runs"].as_array().into_iter().flatten().filter_map(|r| r["text"].as_str()).collect() };
    match v {
        Value::Array(l) => l.iter().for_each(|v| walk(v, see)),
        Value::Object(d) => {
            if let Some(c) = d.get("musicCardShelfRenderer") {
                see(c, &text(&c["title"]), &text(&c["subtitle"]));
            }
            if let Some(r) = d.get("musicResponsiveListItemRenderer") {
                let col = |i: usize| text(&r["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"]);
                see(r, &col(0), &col(1));
            }
            d.values().for_each(|v| walk(v, see));
        }
        _ => {}
    }
}

pub fn in_itunes(root: &Value, artist: &str) -> Option<String> {
    let hit = &root["results"][0];
    let (who, want) = (plain(hit["artistName"].as_str()?), plain(artist));
    let same = !who.is_empty() && !want.is_empty() && (who.contains(&want) || want.contains(&who));
    let u = hit["artworkUrl100"].as_str().filter(|u| same && u.starts_with("https://"))?;
    Some(u.replace("100x100", "640x640"))
}
