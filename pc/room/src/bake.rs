//! Bakes the pieces of the scene (photo, covers, record, pin) at the exact size of the screen, on a thread of its own.
//! The window leaves an order on the desk; only the last one counts, and only what changed is redone.
use crate::{air, camera::Camera, scenes::{Air, Brush, Decor, Photo}, paint::*};
use base::Pixels;
use egui::{Color32, ColorImage, Pos2, Rect, pos2, vec2};
use std::sync::{Arc, Condvar, Mutex, atomic::{AtomicU64, Ordering::SeqCst}, mpsc::Sender};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint { None, Fixed(Palette), Album }

/// Text printed on the cover: title, artist, album.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card { pub title: String, pub artist: String, pub album: String }

/// Place on the shelf: empty, or with a cover (`None`: fallback cover).
pub type Slot = Option<Option<Pixels>>;

/// Screen size in pixels and how the photo falls on it.
#[derive(Clone, Copy)]
pub struct Geo { pub cam: &'static Camera, pub k: f32, pub o: egui::Vec2, pub w: usize, pub h: usize }
impl Geo {
    pub fn new(w: usize, h: usize, clear: egui::epaint::MarginF32) -> Self { let s = vec2(w as f32, h as f32); let cam = Camera::of(s); let (k, o) = cam.fit_clear(s, clear); Self { cam, k, o, w, h } }
    fn px(&self, p: Pos2) -> Pos2 { (p.to_vec2() * self.k + self.o).to_pos2() }
    fn quad(&self, q: &[Pos2; 4]) -> [Pos2; 4] { q.map(|p| self.px(p)) }
    /// Rectangle in screen pixels → on the photo.
    fn photo(&self, r: Rect) -> Rect { Rect::from_min_max(((r.min - self.o).to_vec2() / self.k).to_pos2(), ((r.max - self.o).to_vec2() / self.k).to_pos2()) }
    pub fn same(&self, o: &Self) -> bool { (self.w, self.h) == (o.w, o.h) && (self.o - o.o).length() < 0.5 }
}

#[derive(Clone)]
pub struct Want { pub geo: Geo, pub photo: Photo, pub tint: Tint, pub decor: Decor, pub cover: Option<Pixels>, pub card: Card, pub shelf: Vec<Slot> }
pub fn same_art(a: &Option<Pixels>, b: &Option<Pixels>) -> bool { match (a, b) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(a, b), _ => false } }
fn same_slot(a: &Slot, b: &Slot) -> bool { match (a, b) { (None, None) => true, (Some(a), Some(b)) => same_art(a, b), _ => false } }
impl Want {
    fn room(&self, o: &Self) -> bool { self.geo.same(&o.geo) && self.photo == o.photo }
    fn sleeve(&self, o: &Self) -> bool { same_art(&self.cover, &o.cover) && self.card == o.card }
    pub fn same(&self, o: &Self) -> bool { self.room(o) && self.tint == o.tint && self.decor == o.decor && self.sleeve(o) && self.shelf.len() == o.shelf.len() && self.shelf.iter().zip(&o.shelf).all(|(a, b)| same_slot(a, b)) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id { /// The whole photo, small: hides the edge while the window changes size.
    Back, Plate, /// What is in front of the glass, above the snow and the rain.
    Front, Sleeve, Disc, Pin, /// Leaves or drops: a single sheet.
    Weather, /// Tile of snow, rain or dust.
    Air, Shelf(usize) }
/// Finished piece: tiles and where each one goes, in photo pixels. No tiles: it goes away.
pub struct Piece { pub id: Id, pub tiles: Vec<(Rect, ColorImage)> }
pub struct Batch {
    pub pieces: Vec<Piece>,
    pub card: Card,
    /// New scene: camera and photo. Everything changes together.
    pub scene: Option<(&'static Camera, Photo)>,
    /// What falls from the sky now.
    pub sky: Air,
    /// Only the size or a room detail changed: comes in without a transition.
    pub cut: bool,
    /// A new photo came: color of the wash light.
    pub light: Option<Option<Rgb>>,
}

/// The desk where the last order waits.
#[derive(Default)]
pub struct Desk { order: Mutex<(Option<Want>, bool)>, bell: Condvar, turn: AtomicU64 }
impl Desk {
    pub fn put(&self, w: Want) { self.order.lock().unwrap().0 = Some(w); self.turn.fetch_add(1, SeqCst); self.bell.notify_one(); }
    pub fn close(&self) { self.order.lock().unwrap().1 = true; self.turn.fetch_add(1, SeqCst); self.bell.notify_one(); }
    fn take(&self) -> Option<(Want, u64)> {
        let mut g = self.order.lock().unwrap();
        loop {
            if g.1 { return None }
            if let Some(w) = g.0.take() { return Some((w, self.turn.load(SeqCst))) }
            g = self.bell.wait(g).unwrap();
        }
    }
}

/// Piece of the finished photo that the pieces use as light.
struct Bit { x: i32, y: i32, w: usize, h: usize, px: Vec<Color32> }
impl Bit {
    fn at(&self, x: usize, y: usize) -> Px { unpack(self.px[y * self.w + x]) }
}
struct Light { sleeve: Bit, shelf: Vec<Bit>, pin: Bit }

pub fn work(desk: Arc<Desk>, out: Sender<Batch>, wake: impl Fn()) {
    let (mut have, mut light, mut washed, mut album): (Option<Want>, Option<Light>, Option<Palette>, Option<Palette>) = Default::default();
    while let Some((want, turn)) = desk.take() {
        let g = want.geo; let old = have.as_ref();
        let fresh = old.is_none_or(|h| !h.room(&want));
        let new_cover = old.is_none_or(|h| !same_art(&h.cover, &want.cover));
        if new_cover && let Some(c) = &want.cover { album = Some(Palette::of(c)) }
        let wash = match want.tint { Tint::None => None, Tint::Fixed(p) => Some(p), Tint::Album => album };
        let mut batch = Batch { pieces: vec![], card: want.card.clone(), scene: None, sky: want.decor.sky(want.photo), cut: false, light: None };
        // paint, wood and light change the photo, and the covers inherit its light
        let redo = !fresh && old.is_some_and(|h| h.decor.paint() != want.decor.paint() || h.decor.outside(h.photo) != want.decor.outside(want.photo));
        if redo { let Some(l) = plate(&want, wash, &mut batch) else { continue }; light = Some(l); batch.cut = true; washed = wash }
        let dirty = fresh || redo;
        if fresh {
            batch.scene = Some((g.cam, want.photo)); batch.cut = old.is_none_or(|h| h.photo == want.photo);
            let Some(l) = plate(&want, wash, &mut batch) else { continue };
            if desk.turn.load(SeqCst) != turn && old.is_some() && desk.order.lock().unwrap().0.as_ref().is_some_and(|n| !n.room(&want)) { continue } // another size was already ordered
            light = Some(l);
        }
        if old.is_none_or(|h| h.decor.sky(h.photo) != batch.sky) { batch.pieces.push(weather(batch.sky)); batch.pieces.push(Piece { id: Id::Air, tiles: air::tile(batch.sky).map(|i| (Rect::ZERO, i)).into_iter().collect() }) }
        let Some(lit) = &mut light else { continue };
        if dirty || old.is_none_or(|h| !h.sleeve(&want)) { batch.pieces.push(cover(Id::Sleeve, &g, &g.cam.sleeve, &want.cover, &lit.sleeve, !want.card.title.is_empty())) }
        if dirty || new_cover { batch.pieces.push(disc(&g, &want.cover, want.photo, want.decor.bright)) }
        for (i, q) in g.cam.shelf.iter().enumerate() {
            let slot = want.shelf.get(i).unwrap_or(&None);
            if !dirty && old.is_some_and(|h| same_slot(h.shelf.get(i).unwrap_or(&None), slot)) { continue }
            batch.pieces.push(match slot { Some(art) => cover(Id::Shelf(i), &g, q, art, &lit.shelf[i], false), None => Piece { id: Id::Shelf(i), tiles: vec![] } });
        }
        if fresh { for i in g.cam.shelf.len()..4 { batch.pieces.push(Piece { id: Id::Shelf(i), tiles: vec![] }) } }
        if !batch.pieces.is_empty() { if out.send(batch).is_err() { return } wake(); }
        if !fresh && wash != washed { // only the color changed: the covers already went ahead
            let mut b = Batch { pieces: vec![], card: want.card.clone(), scene: None, sky: want.decor.sky(want.photo), cut: false, light: None };
            if let Some(l) = plate(&want, wash, &mut b) { *lit = l; if out.send(b).is_err() { return } wake(); }
        }
        washed = wash; have = Some(want);
    }
}

fn open(bytes: &[u8]) -> Option<image::DynamicImage> { image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok() }
fn whole(w: usize, h: usize) -> Rect { Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32)) }
fn hull(q: &[Pos2]) -> Rect { q.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p))) }
fn integral(r: Rect) -> Rect { Rect::from_min_max(r.min.floor(), r.max.ceil()) }

/// The photo at the size of the screen, with the theme's color wash.
fn plate(want: &Want, wash: Option<Palette>, out: &mut Batch) -> Option<Light> {
    let g = &want.geo; let (photo, mask) = if g.cam.tall { want.photo.room().tall } else { want.photo.room().wide }; let img = open(photo)?.into_rgb8();
    let raw = Raw { px: &img, w: img.width() as usize, h: img.height() as usize, ch: 3 };
    let mut px = resample(&raw, g.photo(whole(g.w, g.h)), g.w, g.h);
    let (bw, bh) = (raw.w / 4, raw.h / 4); let mut back = resample(&raw, whole(raw.w, raw.h), bw, bh);
    drop(img);
    let small = Geo { cam: g.cam, k: 0.25, o: egui::Vec2::ZERO, w: bw, h: bh }; let outside = want.decor.outside(want.photo);
    let mask = if outside || !want.decor.plain() { Some(open(mask)?.into_rgb8()) } else { None };
    if let Some(p) = wash {
        // the covers' paper is left out: a cover doesn't change color
        let far = g.w.max(g.h) as f32 * 0.95 / g.k; // the same reach of the light in both
        for (geo, px) in [(g, &mut px), (&small, &mut back)] { bathe(geo, px, &p, far * geo.k) }
    }
    if let Some(m) = mask.as_ref().filter(|_| !want.decor.plain()) { let b = Brush::new(want.decor); dress(g, &mut px, m, &b); dress(&small, &mut back, m, &b) }
    let bit = |r: Rect| { let r = integral(r); let (x, y, w, h) = (r.left() as i32, r.top() as i32, r.width() as usize, r.height() as usize);
        let at = |v: i32, n: usize| v.clamp(0, n as i32 - 1) as usize;
        Bit { x, y, w, h, px: (0..w * h).map(|i| px[at(y + (i / w) as i32, g.h) * g.w + at(x + (i % w) as i32, g.w)]).collect() } };
    let p = g.cam.pin; let pw = p.width();
    let pin = Rect::from_min_size(pos2(p.left() - pw * 2.6, p.top() - 4.), vec2(pw * 4.8, p.height() + pw * 0.7));
    let light = Light { sleeve: bit(hull(&g.quad(&g.cam.sleeve))), shelf: g.cam.shelf.iter().map(|q| bit(hull(&g.quad(q)))).collect(), pin: bit(Rect::from_min_max(g.px(pin.min), g.px(pin.max))) };
    out.pieces.push(Piece { id: Id::Back, tiles: vec![(Rect::from_min_size(Pos2::ZERO, g.cam.size), ColorImage::new([bw, bh], back))] });
    // in strips: they go up to the GPU one per frame, without stuttering
    let band = (1 << 19) / g.w.max(1) + 1;
    let tiles = px.chunks(band * g.w).enumerate().map(|(i, c)| {
        let (y, h) = ((i * band) as f32, c.len() / g.w);
        (g.photo(Rect::from_min_size(pos2(0., y), vec2(g.w as f32, h as f32))), ColorImage::new([g.w, h], c.to_vec()))
    }).collect();
    out.pieces.push(Piece { id: Id::Plate, tiles });
    out.pieces.push(Piece { id: Id::Front, tiles: mask.filter(|_| outside).map_or(vec![], |m| front(g, &px, &m)) });
    out.pieces.push(spindle(g, &light.pin));
    out.light = Some(wash.map(|p| p.light));
    Some(light)
}

fn bathe(g: &Geo, px: &mut [Color32], p: &Palette, far: f32) {
    let front = g.cam.front().map(|f| f.into_iter().map(|p| g.px(p)).collect::<Vec<_>>());
    let front = front.map(|f| coverage(&f, g.w, g.h));
    let papers: Vec<_> = g.cam.shelf.iter().chain([&g.cam.sleeve]).map(|q| { let q = g.quad(q); (q, hull(&q).expand(1.)) }).collect();
    let lamp = g.px(g.cam.lamp);
    for (y, row) in px.chunks_exact_mut(g.w).enumerate() {
        let fy = y as f32 + 0.5;
        for (x, c) in row.iter_mut().enumerate() {
            let at = pos2(x as f32 + 0.5, fy);
            let mut keep = papers.iter().filter(|(_, r)| r.contains(at)).map(|(q, _)| (inside(q, at.x, at.y) + 0.5).clamp(0., 1.)).fold(0., f32::max);
            if keep > 0. && let Some(f) = &front { keep *= 1. - f[y * g.w + x].min(1.) }
            if keep >= 1. { continue }
            let [r, gr, b, _] = unpack(*c); let was = [r, gr, b];
            let now = mix(p.wash(was, (at - lamp).length() / far), was, keep);
            *c = Color32::from_rgb(byte(now[0].clamp(0., 1.)), byte(now[1].clamp(0., 1.)), byte(now[2].clamp(0., 1.)));
        }
    }
}

/// The mask (half the size of the photo) at a point of the photo, with a smooth transition.
fn mark(m: &image::RgbImage, cam: &Camera, at: Pos2) -> Rgb {
    let (w, h) = (m.width() as usize, m.height() as usize); let x = (at.x * w as f32 / cam.size.x - 0.5).clamp(0., w as f32 - 1.001); let y = (at.y * h as f32 / cam.size.y - 0.5).clamp(0., h as f32 - 1.001);
    let (i, j, fx, fy) = (x as usize, y as usize, x.fract(), y.fract()); let (a, b) = (&m.as_raw()[(j * w + i) * 3..][..6], &m.as_raw()[((j + 1) * w + i) * 3..][..6]);
    std::array::from_fn(|c| { let (t, u) = (a[c] as f32 + (a[c + 3] as f32 - a[c] as f32) * fx, b[c] as f32 + (b[c + 3] as f32 - b[c] as f32) * fx); (t + (u - t) * fy) / 255. })
}
/// Changes the turntable's paint, the wood and the lamp light, point by point, in four strips at once.
fn dress(g: &Geo, px: &mut [Color32], m: &image::RgbImage, b: &Brush) {
    let rows = g.h.div_ceil(4).max(1);
    std::thread::scope(|s| for (n, part) in px.chunks_mut(rows * g.w).enumerate() { s.spawn(move || for (i, c) in part.iter_mut().enumerate() {
        let at = ((pos2((i % g.w) as f32 + 0.5, (n * rows + i / g.w) as f32 + 0.5) - g.o).to_vec2() / g.k).to_pos2(); let k = mark(m, g.cam, at);
        if !b.lit() && k[0] <= 0. && k[1] <= 0. { continue }
        let [r, gr, bl, _] = unpack(*c); let c2 = b.dab([r, gr, bl], k, (at - g.cam.lamp).length_sq()); *c = Color32::from_rgb(byte(c2[0].clamp(0., 1.)), byte(c2[1].clamp(0., 1.)), byte(c2[2].clamp(0., 1.)));
    }); });
}
/// The photo again, only at the window's height, with transparent glass.
fn front(g: &Geo, px: &[Color32], m: &image::RgbImage) -> Vec<(Rect, ColorImage)> {
    let glass = |y: u32| (0..m.width()).any(|x| m.get_pixel(x, y)[2] > 0); let z = g.cam.size.y / m.height() as f32;
    let (Some(top), Some(low)) = ((0..m.height()).find(|&y| glass(y)), (0..m.height()).rev().find(|&y| glass(y))) else { return vec![] };
    let line = |y: f32| (y * z * g.k + g.o.y).clamp(0., g.h as f32) as usize; let (y0, y1) = (line(top as f32 - 1.), line(low as f32 + 2.));
    let band = (1 << 19) / g.w.max(1) + 1;
    (y0..y1).step_by(band).map(|y| {
        let h = band.min(y1 - y);
        let part = (0..g.w * h).map(|i| { let (x, y) = (i % g.w, y + i / g.w); let at = ((pos2(x as f32 + 0.5, y as f32 + 0.5) - g.o).to_vec2() / g.k).to_pos2(); pack(times(unpack(px[y * g.w + x]), 1. - mark(m, g.cam, at)[2])) }).collect();
        (g.photo(Rect::from_min_size(pos2(0., y as f32), vec2(g.w as f32, h as f32))), ColorImage::new([g.w, h], part))
    }).collect()
}

/// Leaves in the wind or drops on the glass.
fn weather(a: Air) -> Piece {
    let file: Option<(&[u8], usize)> = match a { Air::Leaves => Some((include_bytes!("../../../mac/img/leaves.webp"), 640)), Air::Drops => Some((include_bytes!("../../../mac/img/rain.webp"), 1024)), _ => None };
    let tiles = file.and_then(|(b, max)| Some((open(b)?.into_rgba8(), max))).map(|(mut i, max)| {
        for p in i.pixels_mut() { let a = p[3] as u16; for c in 0..3 { p[c] = (p[c] as u16 * a / 255) as u8 } }
        let (w, h) = (i.width() as usize, i.height() as usize);
        let px = resample(&Raw { px: &i, w, h, ch: 4 }, whole(w, h), max, max);
        (Rect::ZERO, ColorImage::new([max, max], px))
    }).into_iter().collect();
    Piece { id: Id::Weather, tiles }
}

/// The square middle of the cover, in `w`×`h`, with the requested edge slack in output points.
fn square(art: &image::RgbaImage, w: usize, h: usize, exact: Rect) -> Vec<Color32> {
    let (iw, ih) = (art.width() as f32, art.height() as f32); let s = iw.min(ih); let (kx, ky) = (s / exact.width(), s / exact.height());
    let min = pos2((iw - s) / 2. - exact.left() * kx, (ih - s) / 2. - exact.top() * ky);
    resample(&Raw { px: art, w: iw as usize, h: ih as usize, ch: 4 }, Rect::from_min_size(min, vec2(w as f32 * kx, h as f32 * ky)), w, h)
}
/// Fallback cover: three stripes and a sun. `x` and `y` from 0 to 1, `p` is the size of a point.
fn spare(x: f32, y: f32, p: f32) -> Rgb {
    let t = ((x - 0.4) * 0.2 + y) / 1.04; let edge = |at: f32| ((t - at) / p + 0.5).clamp(0., 1.);
    let c = mix(mix(hex(0xc9643f), hex(0x7c3527), edge(0.4815)), hex(0x45242a), edge(0.7015));
    mix(c, hex(0xf0c27a), ((0.15 - (x - 0.68).hypot(y - 0.34)) / p + 0.5).clamp(0., 1.))
}

/// The cover is multiplied by the photo's white paper: it inherits the real light.
fn cover(id: Id, g: &Geo, quad: &[Pos2; 4], art: &Option<Pixels>, light: &Bit, titled: bool) -> Piece {
    let o = vec2(light.x as f32, light.y as f32); let q = g.quad(quad).map(|p| p - o); let r = hull(&q); let (w, h) = (light.w, light.h);
    let pic = art.as_ref().map(|a| square(a, w, h, r));
    let sleeve = id == Id::Sleeve;
    let front = g.cam.front().filter(|_| sleeve).map(|f| coverage(&f.into_iter().map(|p| g.px(p) - o).collect::<Vec<_>>(), w, h));
    let shade: &[(f32, f32)] = if g.cam.tall { &[(0.28, 0.), (0.52, 0.55), (0.8, 0.86), (1., 0.86)] } else { &[(0.45, 0.), (0.7, 0.55), (1., 0.86)] };
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h { for x in 0..w {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); let d = inside(&q, fx, fy); let mut a = (d + 0.5).clamp(0., 1.);
        if let Some(f) = &front { a *= 1. - f[y * w + x].min(1.) }
        if a <= 0. { out.push(Color32::TRANSPARENT); continue }
        let (u, v) = ((fx - r.left()) / r.width(), (fy - r.top()) / r.height());
        let c = match &pic { Some(p) => over([0., 0., 0., 1.], unpack(p[y * w + x])), None => solid(spare(u, v, 1. / r.width()), 1.) };
        let l = light.at(x, y); let mut c = [c[0] * l[0], c[1] * l[1], c[2] * l[2], 1.];
        if titled && sleeve { c = over(c, solid(rgb(10, 6, 4), ramp(shade, v))) }
        c = over(c, solid(rgb(60, 50, 40), 0.18 * (2. * g.k - d + 0.5).clamp(0., 1.)));
        out.push(pack(times(c, a)));
    } }
    Piece { id, tiles: vec![(g.photo(Rect::from_min_size(o.to_pos2(), vec2(w as f32, h as f32))), ColorImage::new([w, h], out))] }
}

/// Everything that spins: soft vinyl reflections and the label with the cover, with a feathered edge.
fn disc(g: &Geo, art: &Option<Pixels>, photo: Photo, bright: i32) -> Piece {
    let n = ((2. * g.cam.a * g.k) as usize).clamp(160, 720); let nf = n as f32; let l = (nf * 0.354) as usize; let lf = l as f32; let (tone, dim) = photo.room().shade.unwrap_or(([0.; 3], 0.05)); let dark = (-bright).max(0) as f32 / 100. * 0.3;
    let pic = art.as_ref().map(|a| square(a, l, l, whole(l, l)));
    let shine = [(0., 0.), (0.06, 0.07), (0.13, 0.), (0.4, 0.), (0.49, 0.05), (0.57, 0.), (0.76, 0.), (0.82, 0.04), (0.9, 0.), (1., 0.)];
    let ring = [(0.4, 0.), (0.46, 1.), (0.88, 1.), (0.95, 0.)]; let hub = [(0.82, 1.), (0.9, 0.55), (1., 0.)]; let from = (n - l) / 2;
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n { for x in 0..n {
        let (dx, dy) = (x as f32 + 0.5 - nf / 2., y as f32 + 0.5 - nf / 2.); let r = dx.hypot(dy);
        let t = (dy.atan2(dx) / std::f32::consts::TAU).rem_euclid(1.);
        let mut c = solid(rgb(255, 240, 220), ramp(&shine, t) * ramp(&ring, r / (nf / 2.)));
        c = over(c, solid(hex(0x15100d), ramp(&hub, r / (nf * 0.21))));
        let (ix, iy) = (x.wrapping_sub(from), y.wrapping_sub(from));
        if ix < l && iy < l {
            let p = r / lf; let step = |at: f32| ((at - p) * lf + 0.5).clamp(0., 1.);
            let s = match &pic { Some(p) => unpack(p[iy * l + ix]), None => over(over(solid(hex(0x7c3527), step(0.5)), solid(hex(0xc9643f), step(0.3))), solid(hex(0xf0c27a), step(0.14))) };
            c = over(c, times(over(over(s, solid(tone, dim)), solid([0.; 3], dark)), ramp(&[(0.86, 1.), (1., 0.)], r / (lf / 2.))));
        }
        out.push(pack(c));
    } }
    Piece { id: Id::Disc, tiles: vec![(Rect::ZERO, ColorImage::new([n, n], out))] }
}

/// Center pin: cut out of the photo along its exact outline, with the shadow the spinning label would hide.
fn spindle(g: &Geo, bit: &Bit) -> Piece {
    let p = g.cam.pin; let (l, t, r, b, w, h, m) = (p.left(), p.top(), p.right(), p.bottom(), p.width(), p.height(), p.center().x); let ink = rgb(12, 6, 3);
    let mut shape = vec![pos2(l + 0.4, b - w * 0.12), pos2(l + 0.4, t + h * 0.36)];
    let mut cubic = |a: Pos2, c1: Pos2, c2: Pos2, z: Pos2| shape.extend((1..=10).map(|i| { let s = i as f32 / 10.; let (p, q, r) = (a.lerp(c1, s), c1.lerp(c2, s), c2.lerp(z, s)); p.lerp(q, s).lerp(q.lerp(r, s), s) }));
    cubic(pos2(l + 0.4, t + h * 0.36), pos2(l + 0.4, t + h * 0.1), pos2(m - w * 0.26, t + 0.4), pos2(m, t + 0.4));
    cubic(pos2(m, t + 0.4), pos2(m + w * 0.26, t + 0.4), pos2(r - 0.4, t + h * 0.1), pos2(r - 0.4, t + h * 0.36));
    let (from, c, to) = (pos2(r - 0.4, b - w * 0.12), pos2(m, b + w * 0.1), pos2(l + 0.4, b - w * 0.12));
    shape.push(from); shape.extend((1..8).map(|i| { let s = i as f32 / 8.; from.lerp(c, s).lerp(c.lerp(to, s), s) }));
    let o = vec2(bit.x as f32, bit.y as f32); let mask = coverage(&shape.iter().map(|p| g.px(*p) - o).collect::<Vec<_>>(), bit.w, bit.h);
    let blob = |x: f32, y: f32, c: Pos2, rx: f32, ry: f32, s: &[(f32, f32)]| solid(ink, ramp(s, ((x - c.x) / rx).hypot((y - c.y) / ry)));
    let px = (0..bit.w * bit.h).map(|i| {
        let at = g.photo(Rect::from_min_size(pos2((i % bit.w) as f32 + 0.5, (i / bit.w) as f32 + 0.5) + o, egui::Vec2::ZERO)).min;
        let mut c = blob(at.x, at.y, pos2(m - w * 0.95, b - w * 0.2), w * 1.6, w * 0.27, &[(0., 0.6), (0.45, 0.36), (1., 0.)]);
        c = over(c, blob(at.x, at.y, pos2(m, b - w * 0.1), w * 0.95, w * 0.36, &[(0., 0.85), (0.5, 0.7), (0.72, 0.3), (1., 0.)]));
        let metal = over(bit.at(i % bit.w, i / bit.w), solid(ink, 0.5 * ((at.y - (b - h * 0.4)) / (h * 0.4)).clamp(0., 1.)));
        pack(over(c, times(metal, mask[i].min(1.))))
    }).collect();
    Piece { id: Id::Pin, tiles: vec![(g.photo(Rect::from_min_size(o.to_pos2(), vec2(bit.w as f32, bit.h as f32))), ColorImage::new([bit.w, bit.h], px))] }
}
