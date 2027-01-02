//! Bakes the pieces of the scene (photo, covers, record, pin, painted platter, foreground) at the exact size of the screen,
//! on a thread of its own. The window leaves an order on the desk; only the last one counts, and only what changed is redone.
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicU64, Ordering::SeqCst},
    mpsc::Sender,
};

use base::Pixels;
use egui::{Color32, ColorImage, Pos2, Rect, pos2, vec2};

use crate::{
    air,
    arm::Arm,
    camera::Camera,
    pack::{self, Pack, quad},
    paint::*,
    scenes::{Air, Brush, Decor, Photo},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    None,
    Fixed(Palette),
    Album,
}

/// Text printed on the cover: title, artist, album.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// Place on the shelf: empty, or with a cover (`None`: fallback cover).
pub type Slot = Option<Option<Pixels>>;

/// Where the room's scene comes from: built-in 6 photos or a `.disckotheme` package.
#[derive(Clone)]
pub enum SceneSource {
    Builtin(Photo),
    Pack { pack: Arc<Pack>, key: String },
}

impl SceneSource {
    pub fn same_photo(&self, o: &Self) -> bool {
        match (self, o) {
            (Self::Builtin(a), Self::Builtin(b)) => a == b,
            (Self::Pack { key: a, .. }, Self::Pack { key: b, .. }) => a == b,
            _ => false,
        }
    }

    pub fn is_day(&self) -> bool {
        match self {
            Self::Builtin(p) => p.room().day,
            Self::Pack { pack, .. } => pack.is_day(),
        }
    }

    pub fn is_pane(&self) -> bool {
        match self {
            Self::Builtin(p) => p.room().pane,
            Self::Pack { .. } => false,
        }
    }

    pub fn shade(&self) -> Option<(Rgb, f32)> {
        match self {
            Self::Builtin(p) => p.room().shade,
            Self::Pack { pack, .. } => pack.shade(),
        }
    }

    pub fn default_air(&self) -> Air {
        match self {
            Self::Builtin(p) => p.room().air,
            Self::Pack { pack, .. } => pack.air(),
        }
    }

    pub fn sky(&self, decor: Decor) -> Air {
        decor.sky_for(self.default_air(), self.is_pane())
    }

    pub fn outside(&self, decor: Decor) -> bool {
        self.is_pane() && matches!(self.sky(decor), Air::Rain | Air::Snow)
    }

    pub fn id_tag(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        match self {
            Self::Builtin(p) => (0u8, *p as u8).hash(&mut h),
            Self::Pack { key, .. } => (1u8, key).hash(&mut h),
        }
        h.finish()
    }
}

/// Screen size in pixels and how the photo falls on it.
#[derive(Clone)]
pub struct Geo {
    pub cam: Arc<Camera>,
    pub k: f32,
    pub o: egui::Vec2,
    pub w: usize,
    pub h: usize,
}

impl Geo {
    pub fn new(w: usize, h: usize, clear: egui::epaint::MarginF32, cam: Arc<Camera>) -> Self {
        let s = vec2(w as f32, h as f32);
        let (k, o) = cam.fit_clear(s, clear);
        Self { cam, k, o, w, h }
    }
    pub fn px(&self, p: Pos2) -> Pos2 { (p.to_vec2() * self.k + self.o).to_pos2() }
    pub fn quad(&self, q: &[Pos2; 4]) -> [Pos2; 4] { q.map(|p| self.px(p)) }
    /// Rectangle in screen pixels → on the photo.
    pub fn photo(&self, r: Rect) -> Rect {
        Rect::from_min_max(((r.min - self.o).to_vec2() / self.k).to_pos2(), ((r.max - self.o).to_vec2() / self.k).to_pos2())
    }
    pub fn same_frame(&self, o: &Self) -> bool {
        (self.w, self.h) == (o.w, o.h) && (self.o - o.o).length() < 0.5 && (self.k - o.k).abs() < 1e-5
    }
    pub fn same(&self, o: &Self) -> bool {
        self.same_frame(o) && self.cam == o.cam
    }
}

#[derive(Clone)]
pub struct Want {
    pub geo: Geo,
    pub source: SceneSource,
    pub tint: Tint,
    pub decor: Decor,
    pub cover: Option<Pixels>,
    pub card: Card,
    pub shelf: Vec<Slot>,
    /// Fast path in the editor: keep the already-baked photo plate and only re-bake moving pieces.
    pub keep_plate: bool,
}

pub fn same_art(a: &Option<Pixels>, b: &Option<Pixels>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}
fn same_slot(a: &Slot, b: &Slot) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same_art(a, b),
        _ => false,
    }
}

impl Want {
    fn same_plate(&self, o: &Self) -> bool {
        self.geo.same_frame(&o.geo) && self.source.same_photo(&o.source) && self.geo.cam.tall == o.geo.cam.tall
    }
    fn room(&self, o: &Self) -> bool {
        self.geo.same(&o.geo) && self.source.same_photo(&o.source)
    }
    fn sleeve(&self, o: &Self) -> bool {
        same_art(&self.cover, &o.cover) && self.card == o.card
    }
    pub fn same(&self, o: &Self) -> bool {
        self.room(o)
            && self.tint == o.tint
            && self.decor == o.decor
            && self.sleeve(o)
            && self.shelf.len() == o.shelf.len()
            && self.shelf.iter().zip(&o.shelf).all(|(a, b)| same_slot(a, b))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    /// The whole photo, small: hides the edge while the window changes size.
    Back,
    Plate,
    /// What is in front of the glass, above the snow and the rain.
    Front,
    /// Painted vinyl & arm base (when the photo has no turntable).
    Vinyl,
    Sleeve,
    Disc,
    Pin,
    /// Foreground cutout (`front.paths` / `front.mask`) drawn above arm and disc.
    Overlay,
    /// Leaves or drops: a single sheet.
    Weather,
    /// Tile of snow, rain or dust.
    Air,
    Shelf(usize),
}

/// Finished piece: tiles and where each one goes, in photo pixels. No tiles: it goes away.
pub struct Piece {
    pub id: Id,
    pub tiles: Vec<(Rect, ColorImage)>,
}

pub struct Batch {
    pub pieces: Vec<Piece>,
    pub card: Card,
    /// New scene: camera and source. Everything changes together.
    pub scene: Option<(Arc<Camera>, SceneSource)>,
    /// What falls from the sky now.
    pub sky: Air,
    /// Only the size or a room detail changed: comes in without a transition.
    pub cut: bool,
    /// A new photo came: color of the wash light.
    pub light: Option<Option<Rgb>>,
}

/// The desk where the last order waits.
#[derive(Default)]
pub struct Desk {
    order: Mutex<(Option<Want>, bool)>,
    bell: Condvar,
    turn: AtomicU64,
}
impl Desk {
    pub fn put(&self, w: Want) {
        self.order.lock().unwrap().0 = Some(w);
        self.turn.fetch_add(1, SeqCst);
        self.bell.notify_one();
    }
    pub fn close(&self) {
        self.order.lock().unwrap().1 = true;
        self.turn.fetch_add(1, SeqCst);
        self.bell.notify_one();
    }
    fn take(&self) -> Option<(Want, u64)> {
        let mut g = self.order.lock().unwrap();
        loop {
            if g.1 {
                return None;
            }
            if let Some(w) = g.0.take() {
                return Some((w, self.turn.load(SeqCst)));
            }
            g = self.bell.wait(g).unwrap();
        }
    }
}

/// Piece of the finished photo that the pieces use as light.
pub struct Bit {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    px: Vec<Color32>,
}
impl Bit {
    fn at(&self, x: usize, y: usize) -> Px {
        unpack(self.px[y * self.w + x])
    }
}

/// Retained full plate pixels so `keep_plate` edits in the editor can slice fresh light regions instantly.
struct PlateCache {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}
impl PlateCache {
    fn bit(&self, r: Rect) -> Bit {
        let r = integral(r);
        let (x, y, w, h) = (r.left() as i32, r.top() as i32, (r.width() as usize).max(1), (r.height() as usize).max(1));
        let at = |v: i32, n: usize| v.clamp(0, n as i32 - 1) as usize;
        Bit {
            x,
            y,
            w,
            h,
            px: (0..w * h)
                .map(|i| self.px[at(y + (i / w) as i32, self.h) * self.w + at(x + (i % w) as i32, self.w)])
                .collect(),
        }
    }
}

pub fn work(desk: Arc<Desk>, out: Sender<Batch>, wake: impl Fn()) {
    let (mut have, mut cached, mut washed, mut album): (Option<Want>, Option<PlateCache>, Option<Palette>, Option<Palette>) =
        Default::default();
    while let Some((want, turn)) = desk.take() {
        let g = &want.geo;
        let old = have.as_ref();
        let new_cover = old.is_none_or(|h| !same_art(&h.cover, &want.cover));
        if new_cover && let Some(c) = &want.cover {
            album = Some(Palette::of(c));
        }
        let wash = match want.tint {
            Tint::None => None,
            Tint::Fixed(p) => Some(p),
            Tint::Album => album,
        };
        let mut batch = Batch {
            pieces: vec![],
            card: want.card.clone(),
            scene: None,
            sky: want.source.sky(want.decor),
            cut: false,
            light: None,
        };

        let same_plate_geom = old.is_some_and(|h| h.same_plate(&want));
        let keep_only = want.keep_plate && same_plate_geom && cached.is_some() && wash == washed && old.is_some_and(|h| h.decor.paint() == want.decor.paint());
        let fresh = old.is_none_or(|h| !h.room(&want));
        let redo = !fresh
            && old.is_some_and(|h| {
                h.decor.paint() != want.decor.paint() || h.source.outside(h.decor) != want.source.outside(want.decor)
            });

        if keep_only {
            batch.scene = Some((Arc::clone(&g.cam), want.source.clone()));
            batch.cut = true;
            batch.light = Some(wash.map(|p| p.light));
            let cache = cached.as_ref().unwrap();
            let pin_bit = cache.bit(pin_rect(g));
            batch.pieces.push(spindle(g, &pin_bit));
            batch.pieces.push(platter(g));
            batch.pieces.push(foreground(g, &want.source, &cache.px));
        } else if redo {
            let Some(c) = plate(&want, wash, &mut batch) else { continue };
            cached = Some(c);
            batch.cut = true;
            washed = wash;
        } else if fresh {
            batch.scene = Some((Arc::clone(&g.cam), want.source.clone()));
            batch.cut = old.is_none_or(|h| h.source.same_photo(&want.source));
            let Some(c) = plate(&want, wash, &mut batch) else { continue };
            if desk.turn.load(SeqCst) != turn
                && old.is_some()
                && desk.order.lock().unwrap().0.as_ref().is_some_and(|n| !n.room(&want))
            {
                continue;
            }
            cached = Some(c);
        }

        let dirty = fresh || redo || keep_only;
        if old.is_none_or(|h| h.source.sky(h.decor) != batch.sky) {
            batch.pieces.push(weather(batch.sky));
            batch.pieces.push(Piece {
                id: Id::Air,
                tiles: air::tile(batch.sky).map(|i| (Rect::ZERO, i)).into_iter().collect(),
            });
        }
        let Some(cache) = &cached else { continue };
        if dirty || old.is_none_or(|h| !h.sleeve(&want)) {
            let sleeve_bit = cache.bit(hull(&g.quad(&g.cam.sleeve)));
            batch.pieces.push(cover(
                Id::Sleeve,
                g,
                &g.cam.sleeve,
                &want.cover,
                &sleeve_bit,
                !want.card.title.is_empty(),
            ));
        }
        if dirty || new_cover {
            batch.pieces.push(disc(g, &want.cover, &want.source, want.decor.bright));
        }
        let shelf_len = g.cam.shelf.len();
        for (i, q) in g.cam.shelf.iter().enumerate() {
            let slot = want.shelf.get(i).unwrap_or(&None);
            if !dirty && old.is_some_and(|h| same_slot(h.shelf.get(i).unwrap_or(&None), slot)) {
                continue;
            }
            batch.pieces.push(match slot {
                Some(art) => {
                    let sbit = cache.bit(hull(&g.quad(q)));
                    cover(Id::Shelf(i), g, q, art, &sbit, false)
                }
                None => Piece { id: Id::Shelf(i), tiles: vec![] },
            });
        }
        if dirty {
            for i in shelf_len..8 {
                batch.pieces.push(Piece { id: Id::Shelf(i), tiles: vec![] });
            }
        }
        if !batch.pieces.is_empty() {
            if out.send(batch).is_err() {
                return;
            }
            wake();
        }
        if !fresh && !keep_only && wash != washed {
            let mut b = Batch {
                pieces: vec![],
                card: want.card.clone(),
                scene: None,
                sky: want.source.sky(want.decor),
                cut: false,
                light: None,
            };
            if let Some(c) = plate(&want, wash, &mut b) {
                cached = Some(c);
                if out.send(b).is_err() {
                    return;
                }
                wake();
            }
        }
        washed = wash;
        have = Some(want);
    }
}

fn open_webp(bytes: &[u8]) -> Option<image::DynamicImage> {
    image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok()
}
fn whole(w: usize, h: usize) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32))
}
fn hull(q: &[Pos2]) -> Rect {
    q.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p)))
}
fn integral(r: Rect) -> Rect {
    Rect::from_min_max(r.min.floor(), r.max.ceil())
}
fn pin_rect(g: &Geo) -> Rect {
    let p = g.cam.pin;
    let pw = p.width();
    let pin = Rect::from_min_size(pos2(p.left() - pw * 2.6, p.top() - 4.), vec2(pw * 4.8, p.height() + pw * 0.7));
    Rect::from_min_max(g.px(pin.min), g.px(pin.max))
}

/// Loads the source RGB image (built-in WebP or custom JPG/PNG/WebP, or in-memory editor `Pixels`).
fn load_source_rgb(source: &SceneSource, tall: bool) -> Option<(Vec<u8>, usize, usize, usize)> {
    match source {
        SceneSource::Builtin(p) => {
            let (photo, _) = if tall { p.room().tall } else { p.room().wide };
            let img = open_webp(photo)?.into_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            Some((img.into_raw(), w, h, 3))
        }
        SceneSource::Pack { pack, .. } => {
            let layout = pack.layout(tall)?;
            if let Some(rgba) = pack.pics.get(&layout.image) {
                let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                return Some((rgba.as_raw().clone(), w, h, 4));
            }
            let bytes = pack.read_file_bytes(&layout.image).ok()?;
            let img = pack::decode_picture(&bytes)?.into_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            Some((img.into_raw(), w, h, 3))
        }
    }
}

/// The photo at the size of the screen, with the theme's color wash, room details, spindle, platter and foreground.
fn plate(want: &Want, wash: Option<Palette>, out: &mut Batch) -> Option<PlateCache> {
    let g = &want.geo;
    let (raw_buf, rw, rh, ch) = load_source_rgb(&want.source, g.cam.tall)?;
    let raw = Raw { px: &raw_buf, w: rw, h: rh, ch };
    let mut px = resample(&raw, g.photo(whole(g.w, g.h)), g.w, g.h);
    let (bw, bh) = ((rw / 4).max(1), (rh / 4).max(1));
    let mut back = resample(&raw, whole(rw, rh), bw, bh);
    drop(raw_buf);

    let small = Geo { cam: Arc::clone(&g.cam), k: 0.25, o: egui::Vec2::ZERO, w: bw, h: bh };
    let outside = want.source.outside(want.decor);

    let mask = match &want.source {
        SceneSource::Builtin(p) if outside || !want.decor.plain() => {
            let (_, m) = if g.cam.tall { p.room().tall } else { p.room().wide };
            Some(open_webp(m)?.into_rgb8())
        }
        _ => None,
    };

    if let Some(p) = wash {
        let far = g.w.max(g.h) as f32 * 0.95 / g.k;
        for (geo, buf) in [(g, &mut px), (&small, &mut back)] {
            bathe(geo, buf, &p, far * geo.k);
        }
    }

    if !want.decor.plain() {
        if let Some(m) = mask.as_ref() {
            let b = Brush::new(want.decor);
            dress(g, &mut px, m, &b);
            dress(&small, &mut back, m, &b);
        } else if g.cam.own.as_ref().is_some_and(|o| o.has_light) && (want.decor.bright != 0 || want.decor.warm != 0) {
            // Outside theme: no mask (deck/wood ignored), only lamp light changes if the theme has a light.
            let b = Brush::new(Decor { bright: want.decor.bright, warm: want.decor.warm, ..Default::default() });
            dress_no_mask(g, &mut px, &b);
            dress_no_mask(&small, &mut back, &b);
        }
    }

    let cache = PlateCache { w: g.w, h: g.h, px: px.clone() };
    let pin_bit = cache.bit(pin_rect(g));

    out.pieces.push(Piece {
        id: Id::Back,
        tiles: vec![(Rect::from_min_size(Pos2::ZERO, g.cam.size), ColorImage::new([bw, bh], back))],
    });

    // In strips: uploaded gradually to the GPU without stuttering
    let band = (1 << 19) / g.w.max(1) + 1;
    let tiles = px
        .chunks(band * g.w)
        .enumerate()
        .map(|(i, c)| {
            let (y, h) = ((i * band) as f32, c.len() / g.w);
            (g.photo(Rect::from_min_size(pos2(0., y), vec2(g.w as f32, h as f32))), ColorImage::new([g.w, h], c.to_vec()))
        })
        .collect();
    out.pieces.push(Piece { id: Id::Plate, tiles });
    out.pieces.push(Piece {
        id: Id::Front,
        tiles: mask.filter(|_| outside).map_or(vec![], |m| front(g, &px, &m)),
    });
    out.pieces.push(spindle(g, &pin_bit));
    out.pieces.push(platter(g));
    out.pieces.push(foreground(g, &want.source, &px));
    out.light = Some(wash.map(|p| p.light));
    Some(cache)
}

fn bathe(g: &Geo, px: &mut [Color32], p: &Palette, far: f32) {
    let front_polys = g.cam.front_polys();
    let front_cov = if front_polys.is_empty() {
        None
    } else {
        let mut cov = vec![0f32; g.w * g.h];
        for poly in &front_polys {
            let pts: Vec<Pos2> = poly.iter().map(|&pt| g.px(pt)).collect();
            for (d, s) in cov.iter_mut().zip(coverage(&pts, g.w, g.h)) {
                *d = (*d + s).min(1.);
            }
        }
        Some(cov)
    };
    let shelf_paper = g.cam.own.as_ref().map_or(true, |o| o.shelf_paper);
    let cover_paper = g.cam.own.as_ref().map_or(true, |o| o.paper);
    let mut papers = Vec::new();
    if shelf_paper {
        for q in &g.cam.shelf {
            let q = g.quad(q);
            papers.push((q, hull(&q).expand(1.)));
        }
    }
    if cover_paper {
        let q = g.quad(&g.cam.sleeve);
        papers.push((q, hull(&q).expand(1.)));
    }
    let lamp = g.px(g.cam.lamp);
    for (y, row) in px.chunks_exact_mut(g.w).enumerate() {
        let fy = y as f32 + 0.5;
        for (x, c) in row.iter_mut().enumerate() {
            let at = pos2(x as f32 + 0.5, fy);
            let mut keep = papers
                .iter()
                .filter(|(_, r)| r.contains(at))
                .map(|(q, _)| (inside(q, at.x, at.y) + 0.5).clamp(0., 1.))
                .fold(0., f32::max);
            if keep > 0. && let Some(f) = &front_cov {
                keep *= 1. - f[y * g.w + x].min(1.);
            }
            if keep >= 1. {
                continue;
            }
            let [r, gr, b, _] = unpack(*c);
            let was = [r, gr, b];
            let now = mix(p.wash(was, (at - lamp).length() / far), was, keep);
            *c = Color32::from_rgb(byte(now[0].clamp(0., 1.)), byte(now[1].clamp(0., 1.)), byte(now[2].clamp(0., 1.)));
        }
    }
}

/// The mask (half the size of the photo) at a point of the photo, with a smooth transition.
fn mark(m: &image::RgbImage, cam: &Camera, at: Pos2) -> Rgb {
    let (w, h) = (m.width() as usize, m.height() as usize);
    let x = (at.x * w as f32 / cam.size.x - 0.5).clamp(0., w as f32 - 1.001);
    let y = (at.y * h as f32 / cam.size.y - 0.5).clamp(0., h as f32 - 1.001);
    let (i, j, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
    let (a, b) = (&m.as_raw()[(j * w + i) * 3..][..6], &m.as_raw()[((j + 1) * w + i) * 3..][..6]);
    std::array::from_fn(|c| {
        let (t, u) = (
            a[c] as f32 + (a[c + 3] as f32 - a[c] as f32) * fx,
            b[c] as f32 + (b[c + 3] as f32 - b[c] as f32) * fx,
        );
        (t + (u - t) * fy) / 255.
    })
}

/// Changes the turntable's paint, the wood and the lamp light, point by point, in four strips at once.
fn dress(g: &Geo, px: &mut [Color32], m: &image::RgbImage, b: &Brush) {
    let rows = g.h.div_ceil(4).max(1);
    std::thread::scope(|s| {
        for (n, part) in px.chunks_mut(rows * g.w).enumerate() {
            s.spawn(move || {
                for (i, c) in part.iter_mut().enumerate() {
                    let at = ((pos2((i % g.w) as f32 + 0.5, (n * rows + i / g.w) as f32 + 0.5) - g.o).to_vec2() / g.k).to_pos2();
                    let k = mark(m, &g.cam, at);
                    if !b.lit() && k[0] <= 0. && k[1] <= 0. {
                        continue;
                    }
                    let [r, gr, bl, _] = unpack(*c);
                    let c2 = b.dab([r, gr, bl], k, (at - g.cam.lamp).length_sq());
                    *c = Color32::from_rgb(byte(c2[0].clamp(0., 1.)), byte(c2[1].clamp(0., 1.)), byte(c2[2].clamp(0., 1.)));
                }
            });
        }
    });
}

/// Lamp light adjustment on outside themes (no RGB mask).
fn dress_no_mask(g: &Geo, px: &mut [Color32], b: &Brush) {
    let rows = g.h.div_ceil(4).max(1);
    std::thread::scope(|s| {
        for (n, part) in px.chunks_mut(rows * g.w).enumerate() {
            s.spawn(move || {
                for (i, c) in part.iter_mut().enumerate() {
                    let at = ((pos2((i % g.w) as f32 + 0.5, (n * rows + i / g.w) as f32 + 0.5) - g.o).to_vec2() / g.k).to_pos2();
                    let [r, gr, bl, _] = unpack(*c);
                    let c2 = b.dab([r, gr, bl], [0.; 3], (at - g.cam.lamp).length_sq());
                    *c = Color32::from_rgb(byte(c2[0].clamp(0., 1.)), byte(c2[1].clamp(0., 1.)), byte(c2[2].clamp(0., 1.)));
                }
            });
        }
    });
}

/// The photo again, only at the window's height, with transparent glass.
fn front(g: &Geo, px: &[Color32], m: &image::RgbImage) -> Vec<(Rect, ColorImage)> {
    let glass = |y: u32| (0..m.width()).any(|x| m.get_pixel(x, y)[2] > 0);
    let z = g.cam.size.y / m.height() as f32;
    let (Some(top), Some(low)) = ((0..m.height()).find(|&y| glass(y)), (0..m.height()).rev().find(|&y| glass(y))) else {
        return vec![];
    };
    let line = |y: f32| (y * z * g.k + g.o.y).clamp(0., g.h as f32) as usize;
    let (y0, y1) = (line(top as f32 - 1.), line(low as f32 + 2.));
    let band = (1 << 19) / g.w.max(1) + 1;
    (y0..y1)
        .step_by(band)
        .map(|y| {
            let h = band.min(y1 - y);
            let part = (0..g.w * h)
                .map(|i| {
                    let (x, y) = (i % g.w, y + i / g.w);
                    let at = ((pos2(x as f32 + 0.5, y as f32 + 0.5) - g.o).to_vec2() / g.k).to_pos2();
                    pack(times(unpack(px[y * g.w + x]), 1. - mark(m, &g.cam, at)[2]))
                })
                .collect();
            (g.photo(Rect::from_min_size(pos2(0., y as f32), vec2(g.w as f32, h as f32))), ColorImage::new([g.w, h], part))
        })
        .collect()
}

/// Leaves in the wind or drops on the glass.
fn weather(a: Air) -> Piece {
    let file: Option<(&[u8], usize)> = match a {
        Air::Leaves => Some((include_bytes!("../../../mac/img/leaves.webp"), 640)),
        Air::Drops => Some((include_bytes!("../../../mac/img/rain.webp"), 1024)),
        _ => None,
    };
    let tiles = file
        .and_then(|(b, max)| Some((open_webp(b)?.into_rgba8(), max)))
        .map(|(mut i, max)| {
            for p in i.pixels_mut() {
                let a = p[3] as u16;
                for c in 0..3 {
                    p[c] = (p[c] as u16 * a / 255) as u8;
                }
            }
            let (w, h) = (i.width() as usize, i.height() as usize);
            let px = resample(&Raw { px: &i, w, h, ch: 4 }, whole(w, h), max, max);
            (Rect::ZERO, ColorImage::new([max, max], px))
        })
        .into_iter()
        .collect();
    Piece { id: Id::Weather, tiles }
}

/// The square middle of the cover, in `w`×`h`, with the requested edge slack in output points.
fn square(art: &image::RgbaImage, w: usize, h: usize, exact: Rect) -> Vec<Color32> {
    let (iw, ih) = (art.width() as f32, art.height() as f32);
    let s = iw.min(ih);
    let (kx, ky) = (s / exact.width(), s / exact.height());
    let min = pos2((iw - s) / 2. - exact.left() * kx, (ih - s) / 2. - exact.top() * ky);
    resample(&Raw { px: art, w: iw as usize, h: ih as usize, ch: 4 }, Rect::from_min_size(min, vec2(w as f32 * kx, h as f32 * ky)), w, h)
}

/// Samples the square middle of an RGBA image at `(u, v) in [0, 1]^2` with bilinear interpolation.
fn sample_square(art: &image::RgbaImage, u: f32, v: f32) -> Px {
    let (iw, ih) = (art.width() as usize, art.height() as usize);
    let s = iw.min(ih) as f32;
    let ox = (iw as f32 - s) * 0.5;
    let oy = (ih as f32 - s) * 0.5;
    let x = (ox + u.clamp(0., 1.) * s - 0.5).clamp(0., iw as f32 - 1.001);
    let y = (oy + v.clamp(0., 1.) * s - 0.5).clamp(0., ih as f32 - 1.001);
    let (i, j, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
    let raw = art.as_raw();
    let get = |xi: usize, yi: usize| -> Px {
        let k = (yi * iw + xi) * 4;
        let a = raw[k + 3] as f32 / 255.;
        [raw[k] as f32 / 255. * a, raw[k + 1] as f32 / 255. * a, raw[k + 2] as f32 / 255. * a, a]
    };
    let (c00, c10, c01, c11) = (get(i, j), get(i + 1, j), get(i, j + 1), get(i + 1, j + 1));
    std::array::from_fn(|k| {
        let a = c00[k] + (c10[k] - c00[k]) * fx;
        let b = c01[k] + (c11[k] - c01[k]) * fx;
        a + (b - a) * fy
    })
}

/// Fallback cover: three stripes and a sun. `x` and `y` from 0 to 1, `p` is the size of a point.
fn spare(x: f32, y: f32, p: f32) -> Rgb {
    let t = ((x - 0.4) * 0.2 + y) / 1.04;
    let edge = |at: f32| ((t - at) / p + 0.5).clamp(0., 1.);
    let c = mix(mix(hex(0xc9643f), hex(0x7c3527), edge(0.4815)), hex(0x45242a), edge(0.7015));
    mix(c, hex(0xf0c27a), ((0.15 - (x - 0.68).hypot(y - 0.34)) / p + 0.5).clamp(0., 1.))
}

/// Fast separable box blur (3 passes approximates Gaussian) on a single-channel alpha mask.
fn blur_alpha(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut a = src.to_vec();
    let mut b = vec![0f32; w * h];
    let r = radius.min(w.max(h));
    let inv = 1. / (2 * r + 1) as f32;
    for _ in 0..3 {
        // Horizontal
        for y in 0..h {
            let row = &a[y * w..(y + 1) * w];
            let dst = &mut b[y * w..(y + 1) * w];
            let mut sum = row[0] * (r + 1) as f32;
            for i in 1..=r {
                sum += row[i.min(w - 1)];
            }
            for x in 0..w {
                dst[x] = sum * inv;
                let add = row[(x + r + 1).min(w - 1)];
                let sub = row[x.saturating_sub(r)];
                sum += add - sub;
            }
        }
        // Vertical
        for x in 0..w {
            let mut sum = b[x] * (r + 1) as f32;
            for j in 1..=r {
                sum += b[j.min(h - 1) * w + x];
            }
            for y in 0..h {
                a[y * w + x] = sum * inv;
                let add = b[(y + r + 1).min(h - 1) * w + x];
                let sub = b[y.saturating_sub(r) * w + x];
                sum += add - sub;
            }
        }
    }
    a
}

/// The cover: multiplied by the photo's white paper (`blank: true`) or painted with shadow & mood shade (`blank: false`),
/// with full perspective homography when skewed.
pub fn cover(id: Id, g: &Geo, quad_pts: &[Pos2; 4], art: &Option<Pixels>, light: &Bit, titled: bool) -> Piece {
    let sleeve = id == Id::Sleeve;
    let own = g.cam.own.as_ref();
    let paper = own.map_or(true, |o| if sleeve { o.paper } else { o.shelf_paper });
    let floating = own.is_some_and(|o| !sleeve && o.float);
    let q_scr = g.quad(quad_pts);
    let skewed = own.is_some() && quad::skewed(&q_scr);

    if paper && !skewed {
        // Original fast path: byte-for-byte identical for built-in scenes.
        let o = vec2(light.x as f32, light.y as f32);
        let q = q_scr.map(|p| p - o);
        let r = hull(&q);
        let (w, h) = (light.w, light.h);
        let pic = art.as_ref().map(|a| square(a, w, h, r));
        let front = cut_coverage(g, sleeve, o, w, h);
        let has_cut = !g.cam.front_polys().is_empty();
        let shade: &[(f32, f32)] = if has_cut {
            &[(0.28, 0.), (0.52, 0.55), (0.8, 0.86), (1., 0.86)]
        } else {
            &[(0.45, 0.), (0.7, 0.55), (1., 0.86)]
        };
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = inside(&q, fx, fy);
                let mut a = (d + 0.5).clamp(0., 1.);
                if let Some(f) = &front {
                    a *= 1. - f[y * w + x].min(1.);
                }
                if a <= 0. {
                    out.push(Color32::TRANSPARENT);
                    continue;
                }
                let (u, v) = ((fx - r.left()) / r.width(), (fy - r.top()) / r.height());
                let c = match &pic {
                    Some(p) => over([0., 0., 0., 1.], unpack(p[y * w + x])),
                    None => solid(spare(u, v, 1. / r.width()), 1.),
                };
                let l = light.at(x, y);
                let mut c = [c[0] * l[0], c[1] * l[1], c[2] * l[2], 1.];
                if titled && sleeve {
                    c = over(c, solid(rgb(10, 6, 4), ramp(shade, v)));
                }
                c = over(c, solid(rgb(60, 50, 40), 0.18 * (2. * g.k - d + 0.5).clamp(0., 1.)));
                out.push(pack(times(c, a)));
            }
        }
        return Piece {
            id,
            tiles: vec![(g.photo(Rect::from_min_size(o.to_pos2(), vec2(w as f32, h as f32))), ColorImage::new([w, h], out))],
        };
    }

    // Perspective / non-paper path (port of `Painter.poster` in `Geometry.swift`).
    let shadow_pad = if !paper && !floating { (36. * g.k).ceil() } else { 0. };
    let box_scr = integral(hull(&q_scr).expand(shadow_pad));
    let o = box_scr.min.to_vec2();
    let (w, h) = ((box_scr.width() as usize).max(1), (box_scr.height() as usize).max(1));
    let q = q_scr.map(|p| p - o);
    let warp = quad::Warp::new(&q);
    let qsize = quad::size(&q);
    let front = cut_coverage(g, sleeve, o, w, h);
    let has_cut = !g.cam.front_polys().is_empty();
    let title_shade: &[(f32, f32)] = if has_cut {
        &[(0.28, 0.), (0.52, 0.55), (0.8, 0.86), (1., 0.86)]
    } else {
        &[(0.45, 0.), (0.7, 0.55), (1., 0.86)]
    };
    let mood_shade = own.map_or((rgb(34, 17, 6), 0.3), |o| o.cover_shade);

    // Pre-downscale cover art close to target quad resolution so bilinear sampling stays crisp without aliasing.
    let pre = art.as_ref().map(|a| {
        let side = (qsize.x.max(qsize.y).ceil() as usize).clamp(32, 1024);
        let sq = square(a, side, side, whole(side, side));
        let mut raw = Vec::with_capacity(side * side * 4);
        for c in sq {
            let [r, g, b, al] = c.to_srgba_unmultiplied();
            raw.extend_from_slice(&[r, g, b, al]);
        }
        image::RgbaImage::from_raw(side as u32, side as u32, raw).unwrap()
    });

    // Optional drop shadow behind non-paper, non-floating covers
    let shadow = if !paper && !floating {
        let off = vec2(5. * g.k, 9. * g.k);
        let sq_off: Vec<Pos2> = q.iter().map(|&p| p + off).collect();
        let cov = coverage(&sq_off, w, h);
        let rad = (10. * g.k).round().max(1.) as usize;
        Some(blur_alpha(&cov, w, h, rad))
    } else {
        None
    };

    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = inside(&q, fx, fy);
            let mut a = (d + 0.5).clamp(0., 1.);
            let mut bg = match &shadow {
                Some(sh) => solid([0.; 3], sh[y * w + x] * 0.62),
                None => [0.; 4],
            };
            if let Some(f) = &front {
                let cut_k = 1. - f[y * w + x].min(1.);
                a *= cut_k;
                bg = times(bg, cut_k);
            }
            if a <= 0. {
                out.push(pack(bg));
                continue;
            }
            let (u, v) = match warp {
                Some(wp) => {
                    let uv = wp.back(pos2(fx, fy));
                    (uv.x.clamp(0., 1.), uv.y.clamp(0., 1.))
                }
                None => (0.5, 0.5),
            };
            let mut c = match &pre {
                Some(p) => over([0., 0., 0., 1.], sample_square(p, u, v)),
                None => solid(spare(u, v, 1. / qsize.x.max(1.)), 1.),
            };
            if paper {
                let lx = (box_scr.min.x as i32 + x as i32 - light.x).clamp(0, light.w as i32 - 1) as usize;
                let ly = (box_scr.min.y as i32 + y as i32 - light.y).clamp(0, light.h as i32 - 1) as usize;
                let l = light.at(lx, ly);
                c = [c[0] * l[0], c[1] * l[1], c[2] * l[2], 1.];
            } else {
                c = over(c, solid(mood_shade.0, mood_shade.1));
            }
            if titled && sleeve {
                c = over(c, solid(rgb(10, 6, 4), ramp(title_shade, v)));
            }
            c = over(c, solid(rgb(60, 50, 40), 0.18 * (2. * g.k - d + 0.5).clamp(0., 1.)));
            out.push(pack(over(bg, times(c, a))));
        }
    }
    Piece {
        id,
        tiles: vec![(g.photo(Rect::from_min_size(o.to_pos2(), vec2(w as f32, h as f32))), ColorImage::new([w, h], out))],
    }
}

fn cut_coverage(g: &Geo, sleeve: bool, o: egui::Vec2, w: usize, h: usize) -> Option<Vec<f32>> {
    if !sleeve {
        return None;
    }
    let polys = g.cam.front_polys();
    if polys.is_empty() {
        return None;
    }
    let mut cov = vec![0f32; w * h];
    for poly in polys {
        let pts: Vec<Pos2> = poly.into_iter().map(|p| g.px(p) - o).collect();
        for (d, s) in cov.iter_mut().zip(coverage(&pts, w, h)) {
            *d = (*d + s).min(1.);
        }
    }
    Some(cov)
}

/// Everything that spins: soft vinyl reflections and the label with the cover, with a feathered edge.
pub fn disc(g: &Geo, art: &Option<Pixels>, source: &SceneSource, bright: i32) -> Piece {
    let n = ((2. * g.cam.a * g.k) as usize).clamp(160, 720);
    let nf = n as f32;
    let l = (nf * 0.354) as usize;
    let lf = l as f32;
    let (tone, dim) = source.shade().unwrap_or(([0.; 3], 0.05));
    let dark = (-bright).max(0) as f32 / 100. * 0.3;
    let pic = art.as_ref().map(|a| square(a, l, l, whole(l, l)));
    let shine = [(0., 0.), (0.06, 0.07), (0.13, 0.), (0.4, 0.), (0.49, 0.05), (0.57, 0.), (0.76, 0.), (0.82, 0.04), (0.9, 0.), (1., 0.)];
    let ring = [(0.4, 0.), (0.46, 1.), (0.88, 1.), (0.95, 0.)];
    let hub = [(0.82, 1.), (0.9, 0.55), (1., 0.)];
    let from = (n - l) / 2;
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - nf / 2., y as f32 + 0.5 - nf / 2.);
            let r = dx.hypot(dy);
            let t = (dy.atan2(dx) / std::f32::consts::TAU).rem_euclid(1.);
            let mut c = solid(rgb(255, 240, 220), ramp(&shine, t) * ramp(&ring, r / (nf / 2.)));
            c = over(c, solid(hex(0x15100d), ramp(&hub, r / (nf * 0.21))));
            let (ix, iy) = (x.wrapping_sub(from), y.wrapping_sub(from));
            if ix < l && iy < l {
                let p = r / lf;
                let step = |at: f32| ((at - p) * lf + 0.5).clamp(0., 1.);
                let s = match &pic {
                    Some(p) => unpack(p[iy * l + ix]),
                    None => over(over(solid(hex(0x7c3527), step(0.5)), solid(hex(0xc9643f), step(0.3))), solid(hex(0xf0c27a), step(0.14))),
                };
                c = over(c, times(over(over(s, solid(tone, dim)), solid([0.; 3], dark)), ramp(&[(0.86, 1.), (1., 0.)], r / (lf / 2.))));
            }
            out.push(pack(c));
        }
    }
    Piece { id: Id::Disc, tiles: vec![(Rect::ZERO, ColorImage::new([n, n], out))] }
}

/// Center pin: cut out of the photo along its exact outline, or procedural steel gradient when `pin` wasn't measured.
pub fn spindle(g: &Geo, bit: &Bit) -> Piece {
    let p = g.cam.pin;
    let (l, t, r, b, w, h, m) = (p.left(), p.top(), p.right(), p.bottom(), p.width(), p.height(), p.center().x);
    let ink_c = rgb(12, 6, 3);
    let mut shape = vec![pos2(l + 0.4, b - w * 0.12), pos2(l + 0.4, t + h * 0.36)];
    let mut cubic = |a: Pos2, c1: Pos2, c2: Pos2, z: Pos2| {
        shape.extend((1..=10).map(|i| {
            let s = i as f32 / 10.;
            let (p, q, r) = (a.lerp(c1, s), c1.lerp(c2, s), c2.lerp(z, s));
            p.lerp(q, s).lerp(q.lerp(r, s), s)
        }));
    };
    cubic(pos2(l + 0.4, t + h * 0.36), pos2(l + 0.4, t + h * 0.1), pos2(m - w * 0.26, t + 0.4), pos2(m, t + 0.4));
    cubic(pos2(m, t + 0.4), pos2(m + w * 0.26, t + 0.4), pos2(r - 0.4, t + h * 0.1), pos2(r - 0.4, t + h * 0.36));
    let (from, c, to) = (pos2(r - 0.4, b - w * 0.12), pos2(m, b + w * 0.1), pos2(l + 0.4, b - w * 0.12));
    shape.push(from);
    shape.extend((1..8).map(|i| {
        let s = i as f32 / 8.;
        from.lerp(c, s).lerp(c.lerp(to, s), s)
    }));
    let o = vec2(bit.x as f32, bit.y as f32);
    let mask = coverage(&shape.iter().map(|p| g.px(*p) - o).collect::<Vec<_>>(), bit.w, bit.h);
    let blob = |x: f32, y: f32, c: Pos2, rx: f32, ry: f32, s: &[(f32, f32)]| solid(ink_c, ramp(s, ((x - c.x) / rx).hypot((y - c.y) / ry)));
    let steel = g.cam.own.as_ref().is_some_and(|o| o.steel);
    let steel_stops: [(f32, Rgb); 4] = [(0., hex(0x5d5852)), (0.35, hex(0xf2ede4)), (0.6, hex(0x9b958d)), (1., hex(0x45413c))];
    let px = (0..bit.w * bit.h)
        .map(|i| {
            let at = g.photo(Rect::from_min_size(pos2((i % bit.w) as f32 + 0.5, (i / bit.w) as f32 + 0.5) + o, egui::Vec2::ZERO)).min;
            let mut c = blob(at.x, at.y, pos2(m - w * 0.95, b - w * 0.2), w * 1.6, w * 0.27, &[(0., 0.6), (0.45, 0.36), (1., 0.)]);
            c = over(c, blob(at.x, at.y, pos2(m, b - w * 0.1), w * 0.95, w * 0.36, &[(0., 0.85), (0.5, 0.7), (0.72, 0.3), (1., 0.)]));
            let base = if steel {
                let u = ((at.x - l) / w.max(0.01)).clamp(0., 1.);
                solid(grad_rgb(&steel_stops, u), 1.)
            } else {
                bit.at(i % bit.w, i / bit.w)
            };
            let metal = over(base, solid(ink_c, 0.5 * ((at.y - (b - h * 0.4)) / (h * 0.4)).clamp(0., 1.)));
            pack(over(c, times(metal, mask[i].min(1.))))
        })
        .collect();
    Piece {
        id: Id::Pin,
        tiles: vec![(g.photo(Rect::from_min_size(o.to_pos2(), vec2(bit.w as f32, bit.h as f32))), ColorImage::new([bit.w, bit.h], px))],
    }
}

fn grad_rgb(stops: &[(f32, Rgb)], t: f32) -> Rgb {
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let f = (t - w[0].0) / (w[1].0 - w[0].0).max(1e-6);
            return mix(w[0].1, w[1].1, f);
        }
    }
    stops[stops.len() - 1].1
}

/// Painted vinyl platter & optional steel arm base post for photos without a turntable (`Geometry.swift:150-191`).
pub fn platter(g: &Geo) -> Piece {
    let Some(own) = &g.cam.own else {
        return Piece { id: Id::Vinyl, tiles: vec![] };
    };
    if !own.vinyl && !own.post {
        return Piece { id: Id::Vinyl, tiles: vec![] };
    }
    let cam = &g.cam;
    let ring = |r: f32, h: f32, center: Pos2| -> Vec<Pos2> {
        (0..120)
            .map(|i| {
                let t = i as f32 / 120. * std::f32::consts::TAU;
                cam.at(center.x + r * t.cos(), center.y + r * t.sin(), h)
            })
            .collect()
    };
    let foot = Arm::new(Arc::clone(cam)).base();
    let mut all = Vec::new();
    if own.vinyl {
        all.extend(ring(1.12, -0.1, Pos2::ZERO));
        all.extend(ring(1.12, 0.05, Pos2::ZERO));
    }
    if own.post {
        all.extend(ring(0.2, -0.05, foot));
        all.extend(ring(0.2, 0.12, foot));
    }
    let box_photo = quad::bbox(&all).expand(40.);
    let box_scr = integral(Rect::from_min_max(g.px(box_photo.min), g.px(box_photo.max)));
    let o = box_scr.min.to_vec2();
    let (w, h) = ((box_scr.width() as usize).max(1), (box_scr.height() as usize).max(1));
    if w * h > 8_000_000 {
        return Piece { id: Id::Vinyl, tiles: vec![] };
    }

    let mut buf = vec![[0f32; 4]; w * h];
    let to_local = |pts: &[Pos2]| -> Vec<Pos2> { pts.iter().map(|&p| g.px(p) - o).collect() };

    let fill_solid = |buf: &mut [Px], pts: &[Pos2], color: Rgb, alpha: f32| {
        let local = to_local(pts);
        let cov = coverage(&local, w, h);
        for (dst, a) in buf.iter_mut().zip(cov) {
            if a > 0. {
                *dst = over(*dst, solid(color, a * alpha));
            }
        }
    };

    let fill_hgrad = |buf: &mut [Px], pts: &[Pos2], stops: &[(f32, Rgb)]| {
        let local = to_local(pts);
        let b = quad::bbox(&local);
        let bw = b.width().max(1.);
        let cov = coverage(&local, w, h);
        for (idx, (dst, a)) in buf.iter_mut().zip(cov).enumerate() {
            if a > 0. {
                let x = (idx % w) as f32 + 0.5;
                let u = ((x - b.min.x) / bw).clamp(0., 1.);
                *dst = over(*dst, solid(grad_rgb(stops, u), a));
            }
        }
    };

    let ground = |buf: &mut [Px], pts: &[Pos2], blur_photo: f32| {
        let off = vec2(8. * g.k, 10. * g.k);
        let local: Vec<Pos2> = pts.iter().map(|&p| g.px(p) - o + off).collect();
        let cov = coverage(&local, w, h);
        let rad = (blur_photo * 0.45 * g.k).round().max(1.) as usize;
        let blurred = blur_alpha(&cov, w, h, rad);
        for (dst, a) in buf.iter_mut().zip(blurred) {
            if a > 0. {
                *dst = over(*dst, solid([0.; 3], a * 0.7));
            }
        }
    };

    let drum = |buf: &mut [Px], r: f32, low: f32, high: f32, center: Pos2, side: &[(f32, Rgb)], top: Rgb| {
        let a = ring(r, low, center);
        let b = ring(r, high, center);
        let mut both = a;
        both.extend_from_slice(&b);
        let h_pts = quad::hull(&both);
        fill_hgrad(buf, &h_pts, side);
        fill_solid(buf, &b, top, 1.);
    };

    if own.vinyl {
        ground(&mut buf, &ring(1.0, -0.06, Pos2::ZERO), 34.);
        let brass = [(0., hex(0x4d3a1b)), (0.25, hex(0xc49a4c)), (0.4, hex(0xffe6ae)), (0.6, hex(0xb0863c)), (1., hex(0x3a2a12))];
        drum(&mut buf, 1.0, -0.07, -0.005, Pos2::ZERO, &brass, hex(0x2a2018));
        let outer = ring(0.99, 0., Pos2::ZERO);
        fill_solid(&mut buf, &outer, hex(0x0e0c0b), 1.);

        // Grooves + two specular light beams clipped to the vinyl surface
        let disc_cov = coverage(&to_local(&ring(0.985, 0., Pos2::ZERO)), w, h);
        let groove_w = (cam.a * 0.0035 * g.k).max(0.6);
        // Project each pixel back onto the record plane `(X, Z)` for exact anti-aliased grooves & specular beams
        let (pc, px_axis, py_axis) = cam.plane();
        // Actually use exact plane inverse via `cam.at` approximations: `Disc::plane` on `(x, y)`
        let w0 = 1.0f32;
        for y in 0..h {
            for x in 0..w {
                let da = disc_cov[y * w + x];
                if da <= 0. {
                    continue;
                }
                let at = ((pos2(x as f32 + 0.5, y as f32 + 0.5) + o - g.o).to_vec2() / g.k).to_pos2();
                let z = ((at.y - cam.cy) * w0) / (cam.b + (at.y - cam.cy) * cam.k);
                let rx = ((at.x - cam.cx) * (w0 - cam.k * z) - cam.d * z) / cam.a;
                let r = rx.hypot(z);
                if (0.39..=0.985).contains(&r) {
                    // Grooves: 34 rings from 0.40 spaced by 0.0171
                    let gi = ((r - 0.4) / 0.0171).round();
                    if (0. ..34.).contains(&gi) {
                        let rr = 0.4 + gi * 0.0171;
                        let dr_px = (r - rr).abs() * cam.a * g.k;
                        let ga = (1.0f32 - dr_px / groove_w).clamp(0., 1.);
                        if ga > 0. {
                            let strength = if (gi as i32) % 9 == 4 { 0.11 } else { 0.045 };
                            buf[y * w + x] = over(buf[y * w + x], solid(rgb(255, 246, 232), ga * strength * da));
                        }
                    }
                    // Two light beams (`t = -2.3` and `t = 0.84`)
                    let ang = z.atan2(rx);
                    for (t_ang, beam_a) in [(-2.3f32, 0.2f32), (0.84, 0.16)] {
                        let diff = (ang - t_ang + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                        let mut acc = 0f32;
                        for j in 0..7 {
                            let bw = 0.05 + j as f32 * 0.035;
                            if diff.abs() < bw {
                                acc += beam_a / 7.;
                            }
                        }
                        if acc > 0. {
                            buf[y * w + x] = over(buf[y * w + x], solid(rgb(255, 238, 214), acc * da));
                        }
                    }
                }
            }
        }
        let _ = (pc, px_axis, py_axis);
        fill_solid(&mut buf, &ring(0.36, 0., Pos2::ZERO), hex(0x15100d), 1.);
        fill_solid(&mut buf, &ring(0.345, 0., Pos2::ZERO), hex(0xd9cfbf), 1.);
    }

    if own.post {
        ground(&mut buf, &ring(0.12, -0.04, foot), 16.);
        let steel = [
            (0., hex(0x2f2b28)), (0.12, hex(0x8f8780)), (0.24, hex(0xe9e2d8)), (0.33, hex(0xa49c93)),
            (0.5, hex(0x5f5953)), (0.62, hex(0x8b847c)), (0.8, hex(0xcfc7bc)), (0.9, hex(0x77706a)), (1., hex(0x2a2623)),
        ];
        drum(&mut buf, 0.115, -0.055, -0.03, foot, &steel, hex(0x86807a));
        drum(&mut buf, 0.074, -0.03, 0.125, foot, &steel, hex(0x9a938b));
        let cap = ring(0.066, 0.125, foot);
        let cap_stops = [(0., hex(0x7d766f)), (0.35, hex(0xd9d2c8)), (0.6, hex(0x8d867e)), (1., hex(0xb8b0a6))];
        fill_hgrad(&mut buf, &cap, &cap_stops);
    }

    // Apply scene mood shade (`sourceAtop`)
    let (sc, sa) = own.cover_shade;
    let out: Vec<Color32> = buf
        .into_iter()
        .map(|p| {
            if p[3] <= 0. {
                return Color32::TRANSPARENT;
            }
            let a = p[3];
            let un = [p[0] / a, p[1] / a, p[2] / a];
            let lit = mix(un, sc, sa);
            pack([lit[0] * a, lit[1] * a, lit[2] * a, a])
        })
        .collect();

    Piece {
        id: Id::Vinyl,
        tiles: vec![(g.photo(Rect::from_min_size(o.to_pos2(), vec2(w as f32, h as f32))), ColorImage::new([w, h], out))],
    }
}

/// Foreground occluders (`front.paths` and `front.mask`) cut from the lit plate and drawn above arm & disc.
pub fn foreground(g: &Geo, source: &SceneSource, plate_px: &[Color32]) -> Piece {
    let Some(own) = &g.cam.own else {
        return Piece { id: Id::Overlay, tiles: vec![] };
    };
    if own.front.is_empty() && own.mask.is_none() {
        return Piece { id: Id::Overlay, tiles: vec![] };
    }
    let mut alpha = vec![0f32; g.w * g.h];
    for poly in &own.front {
        let pts: Vec<Pos2> = poly.iter().map(|&p| g.px(p)).collect();
        for (d, s) in alpha.iter_mut().zip(coverage(&pts, g.w, g.h)) {
            *d = (*d + s).min(1.);
        }
    }
    if let (Some(mask_name), SceneSource::Pack { pack, .. }) = (&own.mask, source) {
        if let Ok(bytes) = pack.read_file_bytes(mask_name)
            && let Some(mimg) = pack::decode_picture(&bytes)
        {
            let rgba = mimg.into_rgba8();
            let (mw, mh) = (rgba.width() as usize, rgba.height() as usize);
            let k = mw as f32 / g.cam.size.x;
            let raw = rgba.as_raw();
            for y in 0..g.h {
                for x in 0..g.w {
                    let at = ((pos2(x as f32 + 0.5, y as f32 + 0.5) - g.o).to_vec2() / g.k).to_pos2();
                    let mx = (at.x * k - 0.5).clamp(0., mw as f32 - 1.001);
                    let my = (at.y * k - 0.5).clamp(0., mh as f32 - 1.001);
                    let (i, j, fx, fy) = (mx as usize, my as usize, mx.fract(), my.fract());
                    let a00 = raw[(j * mw + i) * 4 + 3] as f32;
                    let a10 = raw[(j * mw + i + 1) * 4 + 3] as f32;
                    let a01 = raw[((j + 1) * mw + i) * 4 + 3] as f32;
                    let a11 = raw[((j + 1) * mw + i + 1) * 4 + 3] as f32;
                    let top = a00 + (a10 - a00) * fx;
                    let bot = a01 + (a11 - a01) * fx;
                    let ma = (top + (bot - top) * fy) / 255.;
                    let dst = &mut alpha[y * g.w + x];
                    *dst = (*dst + ma * (1. - *dst)).min(1.);
                }
            }
        }
    }

    // Only emit bands that actually have non-zero alpha
    let band = (1 << 19) / g.w.max(1) + 1;
    let mut tiles = Vec::new();
    for y0 in (0..g.h).step_by(band) {
        let h = band.min(g.h - y0);
        let slice = &alpha[y0 * g.w..(y0 + h) * g.w];
        if !slice.iter().any(|&a| a > 0.002) {
            continue;
        }
        let part: Vec<Color32> = (0..g.w * h)
            .map(|i| {
                let a = slice[i];
                if a <= 0.002 {
                    Color32::TRANSPARENT
                } else {
                    pack(times(unpack(plate_px[y0 * g.w + i]), a))
                }
            })
            .collect();
        tiles.push((g.photo(Rect::from_min_size(pos2(0., y0 as f32), vec2(g.w as f32, h as f32))), ColorImage::new([g.w, h], part)));
    }
    Piece { id: Id::Overlay, tiles }
}

/// Byte-for-byte proof that exporting built-in scenes to `.disckotheme` and loading them back produces identical pixels.
/// Port of `Trial.proof()` in `mac/Checks.swift`.
pub fn proof() -> Result<(usize, usize), String> {
    let mut pieces = 0usize;
    let mut wrong = 0usize;
    let art = Some(crate::catalog::Catalog::sample_cover(0));
    let card = Card { title: "Fim de Tarde".into(), artist: "Banda Exemplo".into(), album: "Maré Alta".into() };
    let tmp = std::env::temp_dir().join(format!("discko-proof-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;

    for t in crate::scenes::THEMES.iter().skip(2) {
        if !matches!(t.photo, Photo::Morning | Photo::Night | Photo::Rain) {
            continue;
        }
        let pack_obj = Pack::from_scene(t.id, &format!("discko-{}", t.id));
        let zip_path = tmp.join(format!("{}.disckotheme", t.id));
        let dir_path = tmp.join(t.id);
        crate::catalog::Catalog::export(&pack_obj, &zip_path, |n| crate::catalog::builtin_photo_bytes(t.id, n))?;
        let z = crate::zip::Zip::parse(std::fs::read(&zip_path).map_err(|e| e.to_string())?)?;
        let p_zip = Pack::from_zip(&z)?;
        let bundle = p_zip.bundle(|n| z.read(n)?.ok_or_else(|| format!("missing {n}")))?;
        Pack::write_folder(&bundle, &dir_path)?;
        let back = Arc::new(Pack::from_folder(&dir_path)?);

        for &(tall, w, h) in &[(false, 1280usize, 720usize), (false, 1111, 800), (true, 540, 960), (true, 700, 777)] {
            let draw_one = |source: SceneSource, cam: Arc<Camera>, tint: Tint| -> Vec<(String, Vec<u8>)> {
                let g = Geo::new(w, h, Default::default(), cam);
                let want = Want {
                    geo: g.clone(),
                    source: source.clone(),
                    tint,
                    decor: Decor::default(),
                    cover: art.clone(),
                    card: card.clone(),
                    shelf: vec![Some(art.clone()); g.cam.shelf.len()],
                    keep_plate: false,
                };
                let wash = match tint { Tint::Fixed(p) => Some(p), _ => None };
                let mut batch = Batch { pieces: vec![], card: card.clone(), scene: None, sky: source.sky(Decor::default()), cut: false, light: None };
                let cache = plate(&want, wash, &mut batch).unwrap();
                let to_bytes = |p: &Piece| -> Vec<u8> {
                    let mut v = Vec::new();
                    for (_, img) in &p.tiles {
                        for c in img.pixels() {
                            v.extend_from_slice(&c.to_array());
                        }
                    }
                    v
                };
                let mut out = Vec::new();
                for p in &batch.pieces {
                    if matches!(p.id, Id::Plate | Id::Pin | Id::Vinyl | Id::Overlay) {
                        out.push((format!("{:?}", p.id), to_bytes(p)));
                    }
                }
                let sbit = cache.bit(hull(&g.quad(&g.cam.sleeve)));
                out.push(("cover".into(), to_bytes(&cover(Id::Sleeve, &g, &g.cam.sleeve, &art, &sbit, true))));
                out.push(("disc".into(), to_bytes(&disc(&g, &art, &source, 0))));
                for (i, q) in g.cam.shelf.iter().enumerate() {
                    let b = cache.bit(hull(&g.quad(q)));
                    out.push((format!("shelf {i}"), to_bytes(&cover(Id::Shelf(i), &g, q, &art, &b, false))));
                }
                out
            };

            let c_orig = if tall { Arc::clone(&crate::camera::TALL) } else { Arc::clone(&crate::camera::WIDE) };
            let was = draw_one(SceneSource::Builtin(t.photo), c_orig, t.tint);

            let l_back = back.layout(tall).unwrap();
            let c_back = Camera::from_layout(l_back, &back);
            let tint_back = back.palette().map_or(Tint::None, Tint::Fixed);
            let now = draw_one(SceneSource::Pack { pack: Arc::clone(&back), key: back.mark.clone() }, c_back, tint_back);

            if was.len() != now.len() {
                wrong += 1;
            }
            for ((na, a), (nb, b)) in was.iter().zip(now.iter()) {
                pieces += 1;
                if na != nb || a != b {
                    wrong += 1;
                }
            }
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
    Ok((pieces, wrong))
}
