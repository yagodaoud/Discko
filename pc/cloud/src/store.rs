//! Preferences and recents: kept in memory and written to disk together, a little later.
use crate::{Inner, disk, pool::lock};
use base::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

const MOST: usize = 12;

#[derive(Clone)]
pub struct Recent {
    pub item: Item,
    key: String,
    /// The cover as the player sent it, to know whether it changed.
    source: Art,
}

#[derive(Default)]
struct Data {
    prefs: BTreeMap<String, String>,
    recents: Vec<Recent>,
    dirty_prefs: bool,
    dirty_recents: bool,
    pending: bool,
}

#[derive(Default)]
pub struct Store {
    data: Mutex<Data>,
    writing: Mutex<()>,
}

impl Store {
    pub fn load(dir: &Path) -> Self {
        let read = |n: &str| -> Value {
            fs::read(dir.join(n))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        };
        let prefs = read("prefs.json")
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let recents = read("recentes.json")
            .as_array()
            .map(|a| a.iter().filter_map(|r| recent(dir, r)).take(MOST).collect())
            .unwrap_or_default();
        Self {
            data: Mutex::new(Data { prefs, recents, ..Default::default() }),
            writing: Mutex::default(),
        }
    }
    pub fn pref(&self, key: &str) -> Option<String> {
        lock(&self.data).prefs.get(key).cloned()
    }
    pub fn recents(&self) -> Vec<Item> {
        lock(&self.data).recents.iter().map(|r| r.item.clone()).collect()
    }
    pub fn set_recents(&self, items: Vec<Item>) {
        lock(&self.data).recents = items
            .into_iter()
            .map(|item| Recent { key: item.uri.clone(), source: item.art.clone(), item })
            .collect();
    }
}

fn recent(dir: &Path, r: &Value) -> Option<Recent> {
    let s = |k: &str| r[k].as_str().unwrap_or_default().to_string();
    let art = s("art");
    let art = match art.strip_prefix("file:") {
        // just the name: never leaves the covers folder
        Some(n) if n.chars().all(|c| c.is_ascii_hexdigit()) && !n.is_empty() => {
            Art::File(dir.join("capas").join(n))
        }
        _ if art.starts_with("https://") => Art::Url(art),
        _ => return None,
    };
    Some(Recent {
        key: s("key"),
        source: art.clone(),
        item: Item {
            uri: s("uri"),
            title: s("title"),
            subtitle: s("artist"),
            album: s("album"),
            art,
            kind: Kind::Track,
            duration_ms: r["ms"].as_u64().unwrap_or(0),
        },
    })
}

impl Inner {
    pub fn set_pref(self: &Arc<Self>, key: &str, value: &str) {
        {
            let mut d = lock(&self.store.data);
            if d.prefs.get(key).is_some_and(|v| v == value) {
                return;
            }
            d.prefs.insert(key.into(), value.into());
            d.dirty_prefs = true;
        }
        self.save_later();
    }

    /// Notes the track playing, one per album.
    pub fn remember(self: &Arc<Self>, p: &Playback) {
        let Some(t) = &p.track else { return };
        if t.album.is_empty() || t.title.is_empty() || t.art == Art::None {
            return;
        }
        {
            let d = lock(&self.store.data);
            if d.recents.first().is_some_and(|r| r.key == t.key && r.source == t.art) {
                return;
            }
        }
        // the cover in a file (MPRIS) is temporary: keep the content
        let art = match &t.art {
            Art::File(path) => match read_small(path) {
                Some(b) => Art::Bytes(b.into()),
                None => return,
            },
            Art::Url(u) if !u.starts_with("https://") => return,
            a => a.clone(),
        };
        let uri = if t.key.starts_with("spotify:track:") { t.key.clone() } else { String::new() };
        let entry = Recent {
            key: t.key.clone(),
            source: t.art.clone(),
            item: Item {
                uri,
                title: t.title.clone(),
                subtitle: t.artist.clone(),
                album: t.album.clone(),
                art,
                kind: Kind::Track,
                duration_ms: t.duration_ms,
            },
        };
        {
            let mut d = lock(&self.store.data);
            let album = entry.item.album.to_lowercase();
            d.recents.retain(|r| r.item.album.to_lowercase() != album);
            d.recents.insert(0, entry);
            d.recents.truncate(MOST);
            d.dirty_recents = true;
        }
        self.save_later();
        (self.notify)();
    }

    fn save_later(self: &Arc<Self>) {
        if std::mem::replace(&mut lock(&self.store.data).pending, true) {
            return;
        }
        let me = self.clone();
        self.disk.after(Duration::from_millis(300), move || me.save());
    }

    /// Writes what changed.
    pub fn save(&self) {
        let _one = lock(&self.store.writing);
        let (prefs, recents) = {
            let mut d = lock(&self.store.data);
            d.pending = false;
            (
                std::mem::take(&mut d.dirty_prefs).then(|| d.prefs.clone()),
                std::mem::take(&mut d.dirty_recents).then(|| d.recents.clone()),
            )
        };
        let dir = &self.cfg.config_dir;
        if let Some(p) = prefs {
            let body = serde_json::to_vec_pretty(&p).unwrap_or_default();
            if disk::write(&dir.join("prefs.json"), &body).is_err() {
                lock(&self.store.data).dirty_prefs = true;
            }
        }
        // in fake mode the made-up recents never go to disk
        let Some(list) = recents.filter(|_| !self.cfg.fake) else { return };
        let art_dir = dir.join("capas");
        let mut keep = Vec::new();
        let rows: Vec<Value> = list
            .iter()
            .map(|r| {
                let i = &r.item;
                let art = match &i.art {
                    Art::Url(u) => u.clone(),
                    Art::Bytes(b) => {
                        let n = disk::name(b);
                        if !art_dir.join(&n).exists() {
                            let _ = disk::write(&art_dir.join(&n), b);
                        }
                        keep.push(n.clone());
                        format!("file:{n}")
                    }
                    Art::File(p) => {
                        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
                        keep.push(n.clone());
                        format!("file:{n}")
                    }
                    Art::None => String::new(),
                };
                json!({"key": r.key, "uri": i.uri, "title": i.title, "artist": i.subtitle, "album": i.album, "ms": i.duration_ms, "art": art})
            })
            .collect();
        let body = serde_json::to_vec(&rows).unwrap_or_default();
        if disk::write(&dir.join("recentes.json"), &body).is_err() {
            return;
        }
        for e in fs::read_dir(&art_dir).into_iter().flatten().flatten() {
            if !keep.iter().any(|k| e.file_name() == k.as_str()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// Reads an image file, refusing anything huge.
pub fn read_small(path: &Path) -> Option<Vec<u8>> {
    let m = fs::metadata(path).ok()?;
    (m.is_file() && m.len() > 0 && m.len() <= 8 << 20).then(|| fs::read(path).ok())?
}
