//! Covers: downloads, downsizes well and keeps little (compressed in memory and on disk, ready only what is on view).
use crate::{Inner, disk, fake, pool::lock, store::read_small};
use base::*;
use image::imageops::FilterType;
use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Cursor,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

const RAW_MOST: usize = 6 << 20;
const READY_MOST: usize = 24 << 20;
const DISK_MOST: u64 = 40 << 20;

/// Cache that drops the least used once past its cap in bytes.
pub struct Lru<K, V> {
    map: HashMap<K, (V, usize, u64)>,
    bytes: usize,
    clock: u64,
    most: usize,
}
impl<K: Hash + Eq + Clone, V: Clone> Lru<K, V> {
    fn new(most: usize) -> Self {
        Self { map: HashMap::new(), bytes: 0, clock: 0, most }
    }
    pub fn get(&mut self, k: &K) -> Option<V> {
        self.clock += 1;
        let e = self.map.get_mut(k)?;
        e.2 = self.clock;
        Some(e.0.clone())
    }
    pub fn put(&mut self, k: K, v: V, size: usize) {
        self.clock += 1;
        if let Some(old) = self.map.insert(k.clone(), (v, size, self.clock)) {
            self.bytes -= old.1;
        }
        self.bytes += size;
        while self.bytes > self.most {
            let Some(old) = self
                .map
                .iter()
                .filter(|(other, _)| **other != k)
                .min_by_key(|(_, e)| e.2)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.remove(&old);
        }
    }
    fn remove(&mut self, k: &K) {
        if let Some(e) = self.map.remove(k) {
            self.bytes -= e.1;
        }
    }
}

#[cfg(test)]
impl Lru<u32, u32> {
    pub fn default_for_test(most: usize) -> Self {
        Self::new(most)
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
}

pub struct Covers {
    raw: Lru<u64, Arc<[u8]>>,
    ready: Lru<(u64, u32), Pixels>,
    waiting: HashSet<(u64, u32)>,
    /// How many times it failed and when it may try again.
    failed: HashMap<u64, (u32, Instant)>,
    /// Date of the files opened, to notice when the player changes their content.
    seen: HashMap<u64, Option<SystemTime>>,
    written: u32,
}
impl Default for Covers {
    fn default() -> Self {
        Self {
            raw: Lru::new(RAW_MOST),
            ready: Lru::new(READY_MOST),
            waiting: HashSet::new(),
            failed: HashMap::new(),
            seen: HashMap::new(),
            written: 0,
        }
    }
}

/// Cheap identity (called at every frame): an image in bytes is compared by samples.
fn id(art: &Art) -> u64 {
    let mut h = DefaultHasher::new();
    match art {
        Art::None => {}
        Art::Url(u) => (1u8, u).hash(&mut h),
        Art::File(p) => (2u8, p).hash(&mut h),
        Art::Bytes(b) => {
            (3u8, b.len()).hash(&mut h);
            let step = (b.len() / 64).max(32);
            for i in (0..b.len()).step_by(step) {
                h.write(&b[i..(i + 32).min(b.len())]);
            }
            h.write(&b[b.len().saturating_sub(64)..]);
        }
    }
    h.finish()
}

pub fn shrink(data: &[u8], max: u32) -> Option<Pixels> {
    let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    let big = w.max(h);
    if big <= max {
        return Some(Arc::new(img));
    }
    let fit = |v: u32, m: u32| ((v as u64 * m as u64 + big as u64 / 2) / big as u64).max(1) as u32;
    // large reduction: first a coarse cut down to double, then the good filter
    let img = if big > max * 3 {
        image::imageops::thumbnail(&img, fit(w, max * 2), fit(h, max * 2))
    } else {
        img
    };
    Some(Arc::new(image::imageops::resize(&img, fit(w, max), fit(h, max), FilterType::Lanczos3)))
}

impl Inner {
    pub fn cover(self: &Arc<Self>, art: &Art, max: u32) -> Option<Pixels> {
        if *art == Art::None {
            return None;
        }
        let max = max.clamp(1, 2048);
        let id = id(art);
        {
            let mut c = lock(&self.covers);
            if let Some(p) = c.ready.get(&(id, max)) {
                return Some(p);
            }
            if c.failed.get(&id).is_some_and(|f| f.1 > Instant::now()) || !c.waiting.insert((id, max)) {
                return None;
            }
        }
        let (me, art) = (self.clone(), art.clone());
        self.art.run(move || me.load_cover(art, id, max));
        None
    }

    fn load_cover(self: Arc<Self>, art: Art, id: u64, max: u32) {
        let pixels = self.bytes_of(&art, id).and_then(|b| shrink(&b, max));
        let mut c = lock(&self.covers);
        c.waiting.remove(&(id, max));
        match pixels {
            Some(p) => {
                c.failed.remove(&id);
                let size = p.as_raw().len();
                c.ready.put((id, max), p, size);
                drop(c);
                (self.notify)();
            }
            None => {
                // doesn't keep asking nonstop
                let n = c.failed.get(&id).map_or(0, |f| f.0);
                let wait = [30, 120, 600, 3600][n.min(3) as usize];
                c.failed.insert(id, (n + 1, Instant::now() + Duration::from_secs(wait)));
                c.raw.remove(&id);
                if let Art::Url(u) = &art {
                    let _ = fs::remove_file(self.cfg.cache_dir.join("capas").join(disk::name(u.as_bytes())));
                }
            }
        }
    }

    fn bytes_of(&self, art: &Art, id: u64) -> Option<Arc<[u8]>> {
        match art {
            Art::None => None,
            Art::Bytes(b) => Some(b.clone()),
            Art::File(path) => {
                let stamp = fs::metadata(path).and_then(|m| m.modified()).ok();
                lock(&self.covers).seen.insert(id, stamp);
                read_small(path).map(Into::into)
            }
            Art::Url(url) => {
                if let Some(b) = lock(&self.covers).raw.get(&id) {
                    return Some(b);
                }
                if self.cfg.fake {
                    return Some(fake::art(url));
                }
                let dir = self.cfg.cache_dir.join("capas");
                let path = dir.join(disk::name(url.as_bytes()));
                let data: Arc<[u8]> = match read_small(&path) {
                    Some(d) => d.into(),
                    None => {
                        let d: Arc<[u8]> = self.download(url)?.into();
                        // only what really is an image goes to disk
                        image::guess_format(&d).ok()?;
                        if disk::write(&path, &d).is_ok() {
                            let n = {
                                let mut c = lock(&self.covers);
                                c.written += 1;
                                c.written
                            };
                            if n % 20 == 1 {
                                disk::prune(&dir, DISK_MOST, 2000);
                            }
                        }
                        d
                    }
                };
                let len = data.len();
                lock(&self.covers).raw.put(id, data.clone(), len);
                Some(data)
            }
        }
    }

    fn download(&self, url: &str) -> Option<Vec<u8>> {
        if !url.starts_with("https://") && self.cfg.https_only {
            return None;
        }
        let res = self.http.get(url).call().ok()?;
        if res.status().as_u16() != 200 {
            return None;
        }
        res.into_body().into_with_config().limit(8 << 20).read_to_vec().ok()
    }

    /// The player rewrote the cover file: forget the old version.
    pub fn check_file(self: &Arc<Self>, art: &Art) {
        let Art::File(path) = art else { return };
        let id = id(art);
        let Some(old) = lock(&self.covers).seen.get(&id).copied() else { return };
        let stamp = fs::metadata(path).and_then(|m| m.modified()).ok();
        if stamp == old {
            return;
        }
        let mut c = lock(&self.covers);
        c.seen.remove(&id);
        c.failed.remove(&id);
        let keys: Vec<_> = c.ready.map.keys().filter(|k| k.0 == id).copied().collect();
        keys.iter().for_each(|k| c.ready.remove(k));
    }
}
