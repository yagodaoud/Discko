//! Outside theme: a folder or `.disckotheme` (zip) with `theme.json` and images. Only data, never code.
//! Port of `mac/ThemeFile.swift` and the geometry portion of `mac/Geometry.swift`.
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use base::{Pixels, tr, tr1, trn};
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use serde_json::{Map, Number, Value};

use crate::{arm, camera::Camera, paint::Palette, zip::Zip};

pub const FILE: &str = "theme.json";
pub const EXT: &str = "disckotheme";
pub const FORMAT: &str = "discko-theme";
pub const VERSION: u64 = 1;

pub const PIC_SIDE: u32 = 8192;
pub const PIC_AREA: u64 = 34_000_000;

/// The record's outline as the person sees it: the middle, the half width and the lowest point (from the middle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oval {
    pub c: Pos2,
    pub w: f32,
    pub low: Vec2,
}
impl Oval {
    pub fn left(&self) -> Pos2 { pos2(self.c.x - self.w, self.c.y) }
    pub fn right(&self) -> Pos2 { pos2(self.c.x + self.w, self.c.y) }
    pub fn top(&self) -> Pos2 { pos2(self.c.x - self.low.x, self.c.y - self.low.y) }
    pub fn bottom(&self) -> Pos2 { pos2(self.c.x + self.low.x, self.c.y + self.low.y) }
}

/// The record in the photo, with the same numbers as `Camera`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub cx: f32,
    pub cy: f32,
    pub a: f32,
    pub b: f32,
    pub d: f32,
    pub k: f32,
    pub e: f32,
    pub k2: f32,
    /// The app paints the vinyl: the photo doesn't have one.
    pub painted: bool,
    pub pin: Option<Rect>,
}

impl Default for Disc {
    fn default() -> Self {
        Self { cx: 970., cy: 1134., a: 299.3, b: 90., d: -38.5, k: 0.099, e: 285., k2: 0.031, painted: false, pin: None }
    }
}

impl Disc {
    pub const REACH_MIN: f32 = 1.08;
    pub const REACH_MAX: f32 = 1.6;

    pub fn oval(&self) -> Oval {
        let q = 1. - self.k * self.k;
        Oval {
            c: pos2(self.cx + self.d * self.k / q, self.cy + self.b * self.k / q),
            w: self.a / q.sqrt(),
            low: vec2(self.d / q, self.b / q),
        }
    }

    pub fn from_oval(o: Oval, want: Option<f32>, size: Vec2, painted: bool) -> Self {
        let far = 1.05 * size.x.max(size.y);
        let solve = |k: f32| -> (f32, f32, f32, f32) {
            let q = 1. - k * k;
            let a = o.w * q.sqrt();
            let b = o.low.y * q;
            let cy = o.c.y - o.low.y * k;
            let sin = ((b - (cy - size.y / 2.) * k) / a).clamp(0.03, 0.9995);
            (cy, a, b, sin)
        };
        let mut k = want.unwrap_or(0.);
        if want.is_none() {
            for _ in 0..30 {
                let (_, a, _, sin) = solve(k);
                k = (a / far * (1. - sin * sin).sqrt()).min(0.35);
            }
        }
        let (cy, a, b, sin) = solve(k);
        let cos = (1. - sin * sin).sqrt();
        let tilt = if want.is_none() { a / far * sin } else { (k / cos.max(0.2) * sin).min(0.3) };
        let e = (a * cos - (cy - size.y / 2.) * tilt).max(0.).min(a * 1.6);
        Self {
            cx: o.c.x - o.low.x * k,
            cy,
            a,
            b,
            d: o.low.x * (1. - k * k),
            k,
            e,
            k2: tilt,
            painted,
            pin: None,
        }
    }

    pub fn depth(o: Oval, pin_y: f32) -> f32 {
        if o.low.y < 1. { 0. } else { ((o.c.y - pin_y) / o.low.y).clamp(0., 0.35) }
    }

    pub fn at(&self, x: f32, z: f32, h: f32) -> Pos2 {
        let w = 1. - self.k * z - self.k2 * h;
        pos2(self.cx + (self.a * x + self.d * z) / w, self.cy + (self.b * z - self.e * h) / w)
    }

    /// Where the arm's base sits, in record radii.
    pub fn plane(&self, p: Pos2, h: f32) -> Pos2 {
        let w0 = 1. - self.k2 * h;
        let z = ((p.y - self.cy) * w0 + self.e * h) / (self.b + (p.y - self.cy) * self.k);
        pos2(((p.x - self.cx) * (w0 - self.k * z) - self.d * z) / self.a, z)
    }

    pub fn reaches(&self, p: Pos2) -> bool {
        let q = self.plane(p, arm::H);
        let r = q.x.hypot(q.y);
        r.is_finite() && (Self::REACH_MIN..=Self::REACH_MAX).contains(&r)
    }

    pub fn pull(&self, p: Pos2) -> Pos2 {
        let q = self.plane(p, arm::H);
        let r = q.x.hypot(q.y);
        if !r.is_finite() || r <= 0.01 {
            return self.at(1.12, -0.62, arm::H);
        }
        if (Self::REACH_MIN..=Self::REACH_MAX).contains(&r) {
            return p;
        }
        let s = r.clamp(1.09, 1.59) / r;
        self.at(q.x * s, q.y * s, arm::H)
    }
}

/// A piece of outline: M (move), L (line) or Q (quadratic curve, with control point `by`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub kind: char,
    pub to: Pos2,
    pub by: Pos2,
}

impl Stroke {
    pub fn m(to: Pos2) -> Self { Self { kind: 'M', to, by: Pos2::ZERO } }
    pub fn l(to: Pos2) -> Self { Self { kind: 'L', to, by: Pos2::ZERO } }
    pub fn q(by: Pos2, to: Pos2) -> Self { Self { kind: 'Q', to, by } }
}

/// Four corners: top left, top right, bottom right, bottom left.
pub mod quad {
    use egui::{Pos2, Rect, Vec2, pos2, vec2};

    pub fn fits(q: &[Pos2]) -> bool {
        if q.len() != 4 {
            return false;
        }
        (0..4).all(|i| {
            let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
            (b - a).length() >= 24. && (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x) > 200.
        }) && q[1].x > q[0].x
    }

    pub fn hull(pts: &[Pos2]) -> Vec<Pos2> {
        let mut l = pts.to_vec();
        l.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
        let half = |pts: &[Pos2]| -> Vec<Pos2> {
            let mut h: Vec<Pos2> = Vec::new();
            for &p in pts {
                while h.len() > 1 {
                    let (a, b) = (h[h.len() - 2], h[h.len() - 1]);
                    if (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) <= 0. {
                        h.pop();
                    } else {
                        break;
                    }
                }
                h.push(p);
            }
            h.pop();
            h
        };
        let mut out = half(&l);
        l.reverse();
        out.extend(half(&l));
        out
    }

    pub fn bbox(q: &[Pos2]) -> Rect {
        q.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p)))
    }

    pub fn of(r: Rect) -> [Pos2; 4] {
        [pos2(r.min.x, r.min.y), pos2(r.max.x, r.min.y), pos2(r.max.x, r.max.y), pos2(r.min.x, r.max.y)]
    }

    pub fn skewed(q: &[Pos2; 4]) -> bool {
        let b = bbox(q);
        let r = of(b);
        let most = b.width().max(b.height()) * 0.025;
        q.iter().zip(r.iter()).any(|(a, b)| (*a - *b).length() > most)
    }

    pub fn size(q: &[Pos2; 4]) -> Vec2 {
        let far = |i: usize, j: usize| (q[i] - q[j]).length();
        vec2(far(0, 1).max(far(3, 2)), far(0, 3).max(far(1, 2)))
    }

    /// Homography matrix from unit square `[0,1]^2` to quadrilateral `q`.
    #[derive(Clone, Copy, Debug)]
    pub struct Warp {
        m: [f32; 9],
        inv: [f32; 9],
    }

    impl Warp {
        pub fn new(q: &[Pos2; 4]) -> Option<Self> {
            let s = vec2(q[0].x - q[1].x + q[2].x - q[3].x, q[0].y - q[1].y + q[2].y - q[3].y);
            let u = vec2(q[1].x - q[2].x, q[1].y - q[2].y);
            let v = vec2(q[3].x - q[2].x, q[3].y - q[2].y);
            let t = u.x * v.y - v.x * u.y;
            if t.abs() < 1e-6 {
                return None;
            }
            let g = (s.x * v.y - v.x * s.y) / t;
            let h = (u.x * s.y - s.x * u.y) / t;
            let a = q[1].x - q[0].x + g * q[1].x;
            let b = q[3].x - q[0].x + h * q[3].x;
            let c = q[0].x;
            let d = q[1].y - q[0].y + g * q[1].y;
            let e = q[3].y - q[0].y + h * q[3].y;
            let f = q[0].y;
            let m = [a, b, c, d, e, f, g, h, 1.];
            // Invert 3x3 matrix
            let c00 = e - f * h;
            let c01 = -(d - f * g);
            let c02 = d * h - e * g;
            let c10 = -(b - c * h);
            let c11 = a - c * g;
            let c12 = -(a * h - b * g);
            let c20 = b * f - c * e;
            let c21 = -(a * f - c * d);
            let c22 = a * e - b * d;
            let det = a * c00 + b * c01 + c * c02;
            if det.abs() < 1e-9 {
                return None;
            }
            let inv = [
                c00 / det, c10 / det, c20 / det,
                c01 / det, c11 / det, c21 / det,
                c02 / det, c12 / det, c22 / det,
            ];
            Some(Self { m, inv })
        }

        pub fn fwd(&self, p: Pos2) -> Pos2 {
            let w = self.m[6] * p.x + self.m[7] * p.y + self.m[8];
            pos2((self.m[0] * p.x + self.m[1] * p.y + self.m[2]) / w, (self.m[3] * p.x + self.m[4] * p.y + self.m[5]) / w)
        }

        pub fn back(&self, p: Pos2) -> Pos2 {
            let w = self.inv[6] * p.x + self.inv[7] * p.y + self.inv[8];
            pos2((self.inv[0] * p.x + self.inv[1] * p.y + self.inv[2]) / w, (self.inv[3] * p.x + self.inv[4] * p.y + self.inv[5]) / w)
        }
    }
}

/// A photo and where each thing is in it. Width is always 2720 (landscape) or 1530 (portrait).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub image: String,
    pub h: f32,
    pub tall: bool,
    pub disc: Disc,
    pub arm: Option<Pos2>,
    pub post: bool,
    pub light: Option<Pos2>,
    pub sleeve: [Pos2; 4],
    pub blank: bool,
    pub cut: Vec<Stroke>,
    pub shelf: Vec<[Pos2; 4]>,
    pub shelf_blank: bool,
    pub float: bool,
    pub lyrics: Option<Rect>,
    pub front: Vec<Vec<Pos2>>,
    pub mask: Option<String>,
}

impl Layout {
    pub fn w(&self) -> f32 { if self.tall { 1530. } else { 2720. } }
    pub fn size(&self) -> Vec2 { vec2(self.w(), self.h) }

    /// The camera of one of the app's own scenes, in the theme format.
    pub fn from_camera(c: &Camera, image: &str) -> Self {
        let mut cut = Vec::new();
        if c.tall && c.own.is_none() {
            // Same portrait cutout as `Camera::front`, written with M/L/Q strokes to match Mac's `Layout(_:image:)`.
            cut.push(Stroke::m(pos2(600., 1990.)));
            for i in 0..=40 {
                let t = -0.25 + i as f32 / 40. * 1.15;
                cut.push(Stroke::l(c.at(t.sin(), -t.cos(), 0.)));
            }
            for p in [pos2(1000., 1838.), pos2(1074., 1838.), pos2(1074., 1788.)] {
                cut.push(Stroke::l(p));
            }
            cut.push(Stroke::q(pos2(1075., 1773.), pos2(1112., 1773.)));
            cut.push(Stroke::q(pos2(1150., 1773.), pos2(1151., 1788.)));
            cut.push(Stroke::l(pos2(1151., 1838.)));
            cut.push(Stroke::l(pos2(1172., 1838.)));
            cut.push(Stroke::q(pos2(1216., 1839.), pos2(1230., 1862.)));
            cut.push(Stroke::l(pos2(1266., 1990.)));
        }
        Self {
            image: image.to_string(),
            h: c.size.y,
            tall: c.tall,
            disc: Disc {
                cx: c.cx, cy: c.cy, a: c.a, b: c.b, d: c.d, k: c.k, e: c.e, k2: c.k2,
                painted: false,
                pin: Some(c.pin),
            },
            arm: Some(c.hole),
            post: false,
            light: Some(c.lamp),
            sleeve: c.sleeve,
            blank: true,
            cut,
            shelf: c.shelf.clone(),
            shelf_blank: true,
            float: false,
            lyrics: c.wall,
            front: vec![],
            mask: None,
        }
    }

    /// Expands `cut` strokes (`M`/`L`/`Q`) into closed polygons for rasterization.
    pub fn cut_polygons(&self) -> Vec<Vec<Pos2>> {
        let mut polys = Vec::new();
        let mut cur: Vec<Pos2> = Vec::new();
        for s in &self.cut {
            match s.kind {
                'M' => {
                    if cur.len() >= 3 {
                        polys.push(std::mem::take(&mut cur));
                    } else {
                        cur.clear();
                    }
                    cur.push(s.to);
                }
                'L' => cur.push(s.to),
                'Q' => {
                    if let Some(&from) = cur.last() {
                        for i in 1..=8 {
                            let t = i as f32 / 8.;
                            cur.push(from.lerp(s.by, t).lerp(s.by.lerp(s.to, t), t));
                        }
                    }
                }
                _ => {}
            }
        }
        if cur.len() >= 3 {
            polys.push(cur);
        }
        polys
    }

    /// The record passes in front of the cover when the two cross in the photo.
    pub fn crop(&mut self) {
        const N: usize = 72;
        if !self.cut.is_empty() && self.cut.len() != N {
            return;
        }
        let o = self.disc.oval();
        let ring: Vec<Pos2> = (0..N)
            .map(|i| {
                let t = i as f32 / N as f32 * std::f32::consts::TAU;
                pos2(o.c.x + o.w * t.cos() + o.low.x * t.sin(), o.c.y + o.low.y * t.sin())
            })
            .collect();
        if polys_intersect(&ring, &self.sleeve) {
            let r = |v: f32| (v * 100.).round() / 100.;
            self.cut = ring
                .into_iter()
                .enumerate()
                .map(|(i, p)| {
                    let pt = pos2(r(p.x), r(p.y));
                    if i == 0 { Stroke::m(pt) } else { Stroke::l(pt) }
                })
                .collect();
        } else {
            self.cut.clear();
        }
    }
}

/// Checks whether two closed convex/simple polygons intersect (vertex inside or edges crossing).
fn polys_intersect(a: &[Pos2], b: &[Pos2]) -> bool {
    let ba = quad::bbox(a);
    let bb = quad::bbox(b);
    if !ba.intersects(bb) {
        return false;
    }
    let pt_in = |poly: &[Pos2], p: Pos2| -> bool {
        let mut inside = false;
        let n = poly.len();
        for i in 0..n {
            let (u, v) = (poly[i], poly[(i + 1) % n]);
            if (u.y > p.y) != (v.y > p.y) && p.x < (v.x - u.x) * (p.y - u.y) / (v.y - u.y) + u.x {
                inside = !inside;
            }
        }
        inside
    };
    if a.iter().any(|&p| pt_in(b, p)) || b.iter().any(|&p| pt_in(a, p)) {
        return true;
    }
    let segs = |p1: Pos2, p2: Pos2, p3: Pos2, p4: Pos2| -> bool {
        let ccw = |a: Pos2, b: Pos2, c: Pos2| (c.y - a.y) * (b.x - a.x) > (b.y - a.y) * (c.x - a.x);
        ccw(p1, p3, p4) != ccw(p2, p3, p4) && ccw(p1, p2, p3) != ccw(p1, p2, p4)
    };
    for i in 0..a.len() {
        let (a0, a1) = (a[i], a[(i + 1) % a.len()]);
        for j in 0..b.len() {
            let (b0, b1) = (b[j], b[(j + 1) % b.len()]);
            if segs(a0, a1, b0, b1) {
                return true;
            }
        }
    }
    false
}

/// A parsed and validated custom (or stock) theme.
#[derive(Clone, Debug)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub author: String,
    pub link: String,
    pub license: String,
    pub source: String,
    /// "day", "night" or "rain".
    pub mood: String,
    /// "none", "leaves" or "rain".
    pub weather: String,
    pub swatch: [u32; 2],
    pub light: Option<u32>,
    pub ink: Option<u32>,
    pub room_wash: Option<(u32, u32, f32)>,
    pub wide: Option<Layout>,
    pub tall: Option<Layout>,
    /// Folder on disk (None for zip or embedded stock themes).
    pub home: Option<PathBuf>,
    /// Version stamp: changes whenever files on disk or editor edits change.
    pub mark: String,
    /// Came with the app: name is translated, editing makes a copy.
    pub stock: bool,
    /// Embedded raw bytes for stock themes (or unsaved editor bytes).
    pub embedded: HashMap<String, Arc<[u8]>>,
    /// Decoded images kept open in the editor so drags redraw instantly.
    pub pics: HashMap<String, Pixels>,
}

impl Default for Pack {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            author: String::new(),
            link: String::new(),
            license: String::new(),
            source: String::new(),
            mood: "night".into(),
            weather: "none".into(),
            swatch: [0xffb060, 0x3a2015],
            light: None,
            ink: None,
            room_wash: None,
            wide: None,
            tall: None,
            home: None,
            mark: String::new(),
            stock: false,
            embedded: HashMap::new(),
            pics: HashMap::new(),
        }
    }
}

impl Pack {
    pub fn files(&self) -> Vec<String> {
        let mut out = vec![FILE.to_string()];
        out.extend(self.images());
        out
    }

    pub fn images(&self) -> Vec<String> {
        let mut out = Vec::new();
        for l in self.wide.iter().chain(self.tall.iter()) {
            out.push(l.image.clone());
            if let Some(m) = &l.mask {
                out.push(m.clone());
            }
        }
        out
    }

    /// Reads from a folder or a `.disckotheme` zip file.
    pub fn open(path: &Path) -> Result<Self, String> {
        let meta = fs::symlink_metadata(path).map_err(|_| tr("Não encontrei esse tema.").to_string())?;
        if meta.file_type().is_symlink() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            return Err(tr1("O tema tem um atalho no lugar de um arquivo (“{}”).", name));
        }
        if meta.is_dir() {
            Self::from_folder(path)
        } else {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let data = slurp(path, crate::zip::MOST, name)?
                .ok_or_else(|| tr("Não encontrei esse tema.").to_string())?;
            let z = Zip::parse(data)?;
            Self::from_zip(&z)
        }
    }

    pub fn from_folder(dir: &Path) -> Result<Self, String> {
        let mut p = Self::from_reader(|name, most| slurp(&dir.join(name), most, name))?;
        p.home = Some(dir.to_path_buf());
        p.mark = p
            .files()
            .into_iter()
            .map(|f| {
                let (mt, sz) = fs::metadata(dir.join(&f))
                    .ok()
                    .map(|m| {
                        let t = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
                        (t, m.len())
                    })
                    .unwrap_or((0.0, 0));
                format!("{f} {mt:.3} {sz}")
            })
            .collect::<Vec<_>>()
            .join("|");
        Ok(p)
    }

    pub fn from_zip(z: &Zip) -> Result<Self, String> {
        Self::from_reader(|name, most| {
            let Some(d) = z.read(name)? else { return Ok(None) };
            if d.len() > most {
                return Err(trn("“{}” passa de {} MB.", &[name.to_string(), (most >> 20).max(1).to_string()]));
            }
            Ok(Some(d))
        })
    }

    pub fn from_embedded(files: &[(&str, &[u8])], stock: bool) -> Result<Self, String> {
        let map: HashMap<String, Arc<[u8]>> = files.iter().map(|(k, v)| ((*k).to_string(), Arc::from(*v))).collect();
        let mut p = Self::from_reader(|name, most| {
            let Some(d) = map.get(name) else { return Ok(None) };
            if d.len() > most {
                return Err(trn("“{}” passa de {} MB.", &[name.to_string(), (most >> 20).max(1).to_string()]));
            }
            Ok(Some(d.to_vec()))
        })?;
        p.stock = stock;
        p.embedded = map;
        p.mark = format!("stock:{}", p.id);
        Ok(p)
    }

    pub fn from_reader<F>(mut read: F) -> Result<Self, String>
    where
        F: FnMut(&str, usize) -> Result<Option<Vec<u8>>, String>,
    {
        let raw = read(FILE, 1 << 20)?
            .ok_or_else(|| tr("Falta o arquivo theme.json.").to_string())?;
        let val: Value = serde_json::from_slice(&raw)
            .map_err(|_| tr("O theme.json não é um JSON válido.").to_string())?;
        let j = val.as_object().ok_or_else(|| tr("O theme.json não é um JSON válido.").to_string())?;
        let r = Reader { j, at: String::new() };

        if j.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(tr1("Isto não é um tema do Discko (“format” deveria ser “{}”).", FORMAT));
        }
        let v = r.number("version", 1.0..=1e6)?;
        if (v - VERSION as f64).abs() > 1e-9 {
            return Err(tr("Este tema foi feito para uma versão mais nova do Discko. Atualize o app.").to_string());
        }

        let id = r.text("id", 64, true)?;
        if !valid_id(&id) || j.get("id").and_then(Value::as_str) != Some(id.as_str()) {
            return Err(tr1("“{}” só pode ter letras minúsculas, números e hífens, de 3 a 64.", "id"));
        }
        let name = r.text("name", 60, true)?;
        let (mut author, mut link) = (String::new(), String::new());
        if let Some(a) = r.object("author", false)? {
            author = a.text("name", 80, false)?;
            link = a.text("link", 200, false)?;
        }
        if !link.is_empty() && !valid_https(&link) {
            return Err(tr1("“{}” precisa ser um endereço https.", "author.link"));
        }
        let license = r.text("license", 60, false)?;
        let source = r.pick("source", &["", "ai", "photo", "drawing", "3d", "mixed"], "")?;
        let mood = r.pick("mood", &["day", "night", "rain"], "night")?;
        let weather = r.pick("weather", &["none", "leaves", "rain"], "none")?;

        let mut swatch = [0xffb060u32, 0x3a2015];
        let mut light = None;
        let mut ink = None;
        let mut room_wash = None;
        if let Some(c) = r.object("colors", false)? {
            if c.j.contains_key("light") {
                light = Some(c.color("light")?);
            }
            if c.j.contains_key("lyrics") {
                ink = Some(c.color("lyrics")?);
            }
            if let Some(l) = c.j.get("swatch") {
                let arr = l.as_array().filter(|a| a.len() == 2).ok_or_else(|| {
                    trn("“{}” precisa ter {} itens.", &["colors.swatch".into(), "2".into()])
                })?;
                swatch = [parse_color(&arr[0], "colors.swatch")?, parse_color(&arr[1], "colors.swatch")?];
            }
            if let Some(w) = c.object("room", false)? {
                let rm = w.color("room")?;
                let lt = if w.j.contains_key("light") { w.color("light")? } else { light.unwrap_or(0xffa145) };
                let st = w.number("strength", 0.0..=1.0)? as f32;
                room_wash = Some((rm, lt, st));
            }
        }

        let wide = match r.object("wide", false)? {
            Some(o) => Some(parse_layout(&o, false)?),
            None => None,
        };
        let tall = match r.object("tall", false)? {
            Some(o) => Some(parse_layout(&o, true)?),
            None => None,
        };
        if wide.is_none() && tall.is_none() {
            return Err(tr("O tema não tem nenhuma foto: falta “wide” ou “tall”.").to_string());
        }

        for l in wide.iter().chain(tall.iter()) {
            let mut checks = vec![(l.image.as_str(), false)];
            if let Some(m) = &l.mask {
                checks.push((m.as_str(), true));
            }
            for (n, clear) in checks {
                let d = read(n, crate::zip::EACH)?
                    .ok_or_else(|| tr1("Falta a imagem “{}”.", n))?;
                let (w, h) = check_picture(&d, n, clear)?;
                let aspect = h as f64 / w as f64;
                let want = l.h as f64 / l.w() as f64;
                if (aspect / want - 1.0).abs() >= 0.02 {
                    return Err(trn(
                        "A imagem “{}” tem {} por {}, e isso não combina com o “size” do tema.",
                        &[n.to_string(), w.to_string(), h.to_string()],
                    ));
                }
            }
        }

        Ok(Self {
            id,
            name,
            author,
            link,
            license,
            source,
            mood,
            weather,
            swatch,
            light,
            ink,
            room_wash,
            wide,
            tall,
            home: None,
            mark: String::new(),
            stock: false,
            embedded: HashMap::new(),
            pics: HashMap::new(),
        })
    }

    /// Reads raw bytes for an image in this pack (from embedded bytes or folder on disk).
    pub fn read_file_bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        if let Some(b) = self.embedded.get(name) {
            return Ok(b.to_vec());
        }
        if let Some(home) = &self.home {
            return slurp(&home.join(name), crate::zip::EACH, name)?
                .ok_or_else(|| tr1("Falta a imagem “{}”.", name));
        }
        Err(tr1("Falta a imagem “{}”.", name))
    }

    /// Builds a Pack from one of the app's built-in scenes (for `--theme-export`, `--theme-proof` and "Start from a Discko scene").
    pub fn from_scene(theme_id: &str, id: &str) -> Self {
        let t = crate::scenes::THEMES
            .iter()
            .find(|x| x.id == theme_id)
            .unwrap_or(&crate::scenes::THEMES[3]);
        let (mood, weather) = match t.photo {
            crate::scenes::Photo::Morning => ("day", "leaves"),
            crate::scenes::Photo::Rain => ("rain", "rain"),
            crate::scenes::Photo::Golden => ("day", "none"),
            _ => ("night", "none"),
        };
        let room_wash = match t.tint {
            crate::bake::Tint::Fixed(p) => {
                let to_hex = |c: [f32; 3]| {
                    let r = (c[0] * 255.).round() as u32;
                    let g = (c[1] * 255.).round() as u32;
                    let b = (c[2] * 255.).round() as u32;
                    (r << 16) | (g << 8) | b
                };
                Some((to_hex(p.room), to_hex(p.light), p.strength))
            }
            _ => None,
        };
        Self {
            id: id.to_string(),
            name: tr(t.title).to_string(),
            author: "Discko".into(),
            link: String::new(),
            license: "MIT".into(),
            source: "ai".into(),
            mood: mood.into(),
            weather: weather.into(),
            swatch: t.swatch,
            light: None,
            ink: None,
            room_wash,
            wide: Some(Layout::from_camera(&crate::camera::WIDE, "wide.webp")),
            tall: Some(Layout::from_camera(&crate::camera::TALL, "tall.webp")),
            home: None,
            mark: String::new(),
            stock: false,
            embedded: HashMap::new(),
            pics: HashMap::new(),
        }
    }

    /// Serializes `theme.json` cleanly (sorted keys, human-readable compact arrays).
    pub fn to_json(&self) -> Vec<u8> {
        let n = |v: f32| -> Value {
            let d = (v as f64 * 1_000_000.0).round() / 1_000_000.0;
            if (d - d.round()).abs() < 1e-6 {
                Value::Number(Number::from(d.round() as i64))
            } else {
                Number::from_f64(d).map(Value::Number).unwrap_or(Value::from(0))
            }
        };
        let p = |pt: Pos2| Value::Array(vec![n(pt.x), n(pt.y)]);
        let col = |v: u32| Value::String(format!("#{:06x}", v & 0xffffff));

        let layout_val = |l: &Layout| -> Value {
            let d = &l.disc;
            let mut r = Map::new();
            r.insert("center".into(), Value::Array(vec![n(d.cx), n(d.cy)]));
            r.insert("depth".into(), n(d.b));
            r.insert("painted".into(), Value::Bool(d.painted));
            r.insert("perspective".into(), n(d.k));
            if let Some(pin) = d.pin {
                r.insert("pin".into(), Value::Array(vec![n(pin.min.x), n(pin.min.y), n(pin.max.x), n(pin.max.y)]));
            }
            r.insert("rise".into(), n(d.e));
            r.insert("riseShrink".into(), n(d.k2));
            r.insert("skew".into(), n(d.d));
            r.insert("width".into(), n(d.a));

            let mut cov = Map::new();
            cov.insert("blank".into(), Value::Bool(l.blank));
            cov.insert("corners".into(), Value::Array(l.sleeve.iter().map(|&pt| p(pt)).collect()));
            if !l.cut.is_empty() {
                cov.insert(
                    "cut".into(),
                    Value::Array(
                        l.cut
                            .iter()
                            .map(|s| {
                                let mut arr = vec![Value::String(s.kind.to_string())];
                                if s.kind == 'Q' {
                                    arr.push(n(s.by.x));
                                    arr.push(n(s.by.y));
                                }
                                arr.push(n(s.to.x));
                                arr.push(n(s.to.y));
                                Value::Array(arr)
                            })
                            .collect(),
                    ),
                );
            }

            let mut o = Map::new();
            if let Some(a) = l.arm {
                let mut am = Map::new();
                am.insert("base".into(), p(a));
                am.insert("painted".into(), Value::Bool(l.post));
                o.insert("arm".into(), Value::Object(am));
            }
            o.insert("cover".into(), Value::Object(cov));
            if !l.front.is_empty() || l.mask.is_some() {
                let mut fm = Map::new();
                if let Some(m) = &l.mask {
                    fm.insert("mask".into(), Value::String(m.clone()));
                }
                if !l.front.is_empty() {
                    fm.insert(
                        "paths".into(),
                        Value::Array(l.front.iter().map(|poly| Value::Array(poly.iter().map(|&pt| p(pt)).collect())).collect()),
                    );
                }
                o.insert("front".into(), Value::Object(fm));
            }
            o.insert("image".into(), Value::String(l.image.clone()));
            if let Some(lt) = l.light {
                o.insert("light".into(), p(lt));
            }
            if let Some(b) = l.lyrics {
                o.insert("lyrics".into(), Value::Array(vec![n(b.min.x), n(b.min.y), n(b.width()), n(b.height())]));
            }
            o.insert("record".into(), Value::Object(r));
            if !l.shelf.is_empty() {
                let mut sm = Map::new();
                sm.insert("blank".into(), Value::Bool(l.shelf_blank));
                sm.insert(
                    "covers".into(),
                    Value::Array(l.shelf.iter().map(|q| Value::Array(q.iter().map(|&pt| p(pt)).collect())).collect()),
                );
                if l.float {
                    sm.insert("float".into(), Value::Bool(true));
                }
                o.insert("shelf".into(), Value::Object(sm));
            }
            o.insert("size".into(), Value::Array(vec![n(l.w()), n(l.h)]));
            Value::Object(o)
        };

        let mut colors = Map::new();
        if let Some(l) = self.light {
            colors.insert("light".into(), col(l));
        }
        if let Some(k) = self.ink {
            colors.insert("lyrics".into(), col(k));
        }
        if let Some((rm, lt, st)) = self.room_wash {
            let mut wm = Map::new();
            wm.insert("light".into(), col(lt));
            wm.insert("room".into(), col(rm));
            wm.insert("strength".into(), n(st));
            colors.insert("room".into(), Value::Object(wm));
        }
        colors.insert("swatch".into(), Value::Array(vec![col(self.swatch[0]), col(self.swatch[1])]));

        let mut o = Map::new();
        if !self.author.is_empty() {
            let mut am = Map::new();
            if !self.link.is_empty() {
                am.insert("link".into(), Value::String(self.link.clone()));
            }
            am.insert("name".into(), Value::String(self.author.clone()));
            o.insert("author".into(), Value::Object(am));
        }
        o.insert("colors".into(), Value::Object(colors));
        o.insert("format".into(), Value::String(FORMAT.into()));
        o.insert("id".into(), Value::String(self.id.clone()));
        if !self.license.is_empty() {
            o.insert("license".into(), Value::String(self.license.clone()));
        }
        o.insert("mood".into(), Value::String(self.mood.clone()));
        o.insert("name".into(), Value::String(self.name.clone()));
        if !self.source.is_empty() {
            o.insert("source".into(), Value::String(self.source.clone()));
        }
        if let Some(t) = &self.tall {
            o.insert("tall".into(), layout_val(t));
        }
        o.insert("version".into(), Value::Number(Number::from(VERSION)));
        o.insert("weather".into(), Value::String(self.weather.clone()));
        if let Some(w) = &self.wide {
            o.insert("wide".into(), layout_val(w));
        }

        serde_json::to_vec_pretty(&Value::Object(o)).unwrap_or_default()
    }

    /// Re-serializes `theme.json` and pairs it with every referenced image.
    pub fn bundle<F>(&self, mut read: F) -> Result<Vec<(String, Vec<u8>)>, String>
    where
        F: FnMut(&str) -> Result<Vec<u8>, String>,
    {
        let mut seen = HashSet::new();
        let mut out = vec![(FILE.to_string(), self.to_json())];
        for img in self.images() {
            if seen.insert(img.clone()) {
                out.push((img.clone(), read(&img)?));
            }
        }
        Ok(out)
    }

    /// Swaps the destination folder atomically so a failed write leaves the previous folder intact.
    pub fn write_folder(files: &[(String, Vec<u8>)], dest: &Path) -> Result<(), String> {
        let parent = dest.parent().ok_or_else(|| "invalid destination".to_string())?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut rand = [0u8; 8];
        let _ = getrandom::fill(&mut rand);
        let suffix: String = rand.iter().map(|b| format!("{b:02x}")).collect();
        let tmp = parent.join(format!(".novo-{suffix}"));
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let write_all = || -> std::io::Result<()> {
            for (n, d) in files {
                fs::write(tmp.join(n), d)?;
            }
            if dest.exists() {
                let backup = parent.join(format!(".velho-{suffix}"));
                let _ = fs::remove_dir_all(&backup);
                fs::rename(dest, &backup)?;
                if let Err(e) = fs::rename(&tmp, dest) {
                    let _ = fs::rename(&backup, dest);
                    return Err(e);
                }
                let _ = fs::remove_dir_all(&backup);
            } else {
                fs::rename(&tmp, dest)?;
            }
            Ok(())
        };
        let res = write_all();
        if res.is_err() {
            let _ = fs::remove_dir_all(&tmp);
        }
        res.map_err(|e| e.to_string())
    }

    pub fn palette(&self) -> Option<Palette> {
        self.room_wash.map(|(r, l, s)| Palette::new(r, l, s))
    }

    pub fn air(&self) -> crate::scenes::Air {
        match self.weather.as_str() {
            "leaves" => crate::scenes::Air::Leaves,
            "rain" => crate::scenes::Air::Drops,
            _ => crate::scenes::Air::None,
        }
    }

    pub fn is_day(&self) -> bool { self.mood == "day" }

    pub fn shade(&self) -> Option<([f32; 3], f32)> {
        match self.mood.as_str() {
            "day" => None,
            "rain" => Some((crate::paint::rgb(8, 16, 24), 0.34)),
            _ => Some((crate::paint::rgb(30, 14, 4), 0.36)),
        }
    }

    pub fn cover_shade(&self) -> ([f32; 3], f32) {
        match self.mood.as_str() {
            "night" => (crate::paint::rgb(34, 17, 6), 0.30),
            "rain" => (crate::paint::rgb(8, 16, 24), 0.28),
            _ => (crate::paint::rgb(20, 14, 8), 0.08),
        }
    }

    /// Selects the right layout (`tall` or `wide`) for the window shape; falls back to the other if only one exists.
    pub fn layout(&self, tall: bool) -> Option<&Layout> {
        if tall { self.tall.as_ref().or(self.wide.as_ref()) } else { self.wide.as_ref().or(self.tall.as_ref()) }
    }
}

/// Validates a theme ID: `^[a-z0-9][a-z0-9-]{2,63}$`.
pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    (3..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Validates an image filename next to `theme.json`, rejecting reserved Windows device names.
pub fn valid_file(file: &str) -> bool {
    let Some((stem, ext)) = file.rsplit_once('.') else { return false };
    if !matches!(ext, "webp" | "png" | "jpg" | "jpeg") {
        return false;
    }
    let sb = stem.as_bytes();
    if sb.is_empty() || sb.len() > 60 {
        return false;
    }
    if !(sb[0].is_ascii_lowercase() || sb[0].is_ascii_digit()) {
        return false;
    }
    if !sb[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-' || *c == b'_') {
        return false;
    }
    let reserved = matches!(stem, "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && sb[3].is_ascii_digit());
    !reserved
}

fn valid_https(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split('@').next_back().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    !host.is_empty() && !host.contains(char::is_whitespace)
}

// MARK: - JSON reader with field-level errors

struct Reader<'a> {
    j: &'a Map<String, Value>,
    at: String,
}

impl<'a> Reader<'a> {
    fn field(&self, k: &str) -> String {
        if self.at.is_empty() { k.to_string() } else { format!("{}.{k}", self.at) }
    }

    fn text(&self, k: &str, most: usize, need: bool) -> Result<String, String> {
        let Some(v) = self.j.get(k) else {
            if need {
                return Err(tr1("Falta “{}” no theme.json.", self.field(k)));
            }
            return Ok(String::new());
        };
        let s = v.as_str().ok_or_else(|| tr1("“{}” precisa ser um texto.", self.field(k)))?;
        // Strip control chars, newlines, and bidi override/isolate marks
        let cleaned: String = s
            .chars()
            .filter(|&c| {
                !c.is_control()
                    && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
            })
            .collect();
        let trimmed = cleaned.trim().to_string();
        if trimmed.chars().count() > most || trimmed.len() > most * 8 {
            return Err(trn("“{}” passa de {} letras.", &[self.field(k), most.to_string()]));
        }
        if need && trimmed.is_empty() {
            return Err(tr1("Falta “{}” no theme.json.", self.field(k)));
        }
        Ok(trimmed)
    }

    fn pick(&self, k: &str, of: &[&str], default: &str) -> Result<String, String> {
        if !self.j.contains_key(k) {
            return Ok(default.to_string());
        }
        let t = self.text(k, 40, false)?;
        if !of.contains(&t.as_str()) {
            let allowed: Vec<&str> = of.iter().copied().filter(|s| !s.is_empty()).collect();
            return Err(trn("“{}” só aceita: {}.", &[self.field(k), allowed.join(", ")]));
        }
        Ok(t)
    }

    fn object(&self, k: &str, need: bool) -> Result<Option<Reader<'a>>, String> {
        match self.j.get(k) {
            None | Some(Value::Null) => {
                if need {
                    Err(tr1("Falta “{}” no theme.json.", self.field(k)))
                } else {
                    Ok(None)
                }
            }
            Some(Value::Object(o)) => Ok(Some(Reader { j: o, at: self.field(k) })),
            _ => Err(tr1("“{}” está no formato errado.", self.field(k))),
        }
    }

    fn flag(&self, k: &str, default: bool) -> Result<bool, String> {
        match self.j.get(k) {
            None => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(tr1("“{}” precisa ser true ou false.", self.field(k))),
        }
    }

    fn number(&self, k: &str, range: std::ops::RangeInclusive<f64>) -> Result<f64, String> {
        let Some(v) = self.j.get(k) else {
            return Err(tr1("Falta “{}” no theme.json.", self.field(k)));
        };
        let n = parse_num(v, &self.field(k))?;
        if !range.contains(&n) {
            return Err(trn(
                "“{}” precisa ficar entre {} e {}.",
                &[self.field(k), say_num(*range.start()), say_num(*range.end())],
            ));
        }
        Ok(n)
    }

    fn color(&self, k: &str) -> Result<u32, String> {
        let Some(v) = self.j.get(k) else { return Ok(0) };
        parse_color(v, &self.field(k))
    }
}

fn parse_num(v: &Value, name: &str) -> Result<f64, String> {
    let Some(n) = v.as_f64() else {
        return Err(tr1("“{}” precisa ser um número.", name));
    };
    if !n.is_finite() || n.abs() >= 1e6 {
        return Err(tr1("“{}” precisa ser um número.", name));
    }
    Ok(n)
}

fn say_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        format!("{}", (v * 1000.).round() / 1000.)
    }
}

fn parse_list(v: Option<&Value>, n: usize, name: &str) -> Result<Vec<f64>, String> {
    let arr = v.and_then(Value::as_array).filter(|a| a.len() == n).ok_or_else(|| {
        trn("“{}” precisa ter {} itens.", &[name.to_string(), n.to_string()])
    })?;
    arr.iter().map(|x| parse_num(x, name)).collect()
}

fn parse_color(v: &Value, name: &str) -> Result<u32, String> {
    let s = v.as_str().ok_or_else(|| tr1("“{}” precisa ser uma cor como #ffa145.", name))?;
    let b = s.as_bytes();
    if b.len() != 7 || b[0] != b'#' || !b[1..].iter().all(|c| c.is_ascii_hexdigit()) {
        return Err(tr1("“{}” precisa ser uma cor como #ffa145.", name));
    }
    u32::from_str_radix(&s[1..], 16).map_err(|_| tr1("“{}” precisa ser uma cor como #ffa145.", name))
}

fn parse_layout(r: &Reader<'_>, tall: bool) -> Result<Layout, String> {
    let image = r.text("image", 64, true)?;
    let mask = if let Some(f) = r.object("front", false)? {
        if f.j.contains_key("mask") { Some(f.text("mask", 64, true)?) } else { None }
    } else {
        None
    };
    for f in std::iter::once(image.as_str()).chain(mask.as_deref()) {
        if !valid_file(f) {
            return Err(tr1(
                "“{}” não serve como nome de imagem: use letras minúsculas, números, - e _, com .jpg, .png ou .webp, sem pastas nem endereços.",
                f,
            ));
        }
    }

    let at = &r.at;
    let sz = parse_list(r.j.get("size"), 2, &format!("{at}.size"))?;
    let (w, h) = (sz[0], sz[1]);
    let ok_shape = w >= 100. && h >= 100. && if tall { h > w && h <= w * 3.6 } else { w >= h && w <= h * 3.6 };
    if !ok_shape {
        return Err(trn("“{}” não tem o formato de uma foto {}.", &[format!("{at}.size"), tr(if tall { "em pé" } else { "deitada" }).to_string()]));
    }
    let w_norm = if tall { 1530.0f64 } else { 2720.0f64 };
    let z = w_norm / w;
    let h_norm = (h * z) as f32;
    let w_f = w_norm as f32;
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(w_f, h_norm)).expand2(vec2(w_f * 0.1, h_norm * 0.1));

    let point = |v: Option<&Value>, n: &str| -> Result<Pos2, String> {
        let l = parse_list(v, 2, n)?;
        let p = pos2((l[0] * z) as f32, (l[1] * z) as f32);
        if !bounds.contains(p) {
            return Err(tr1("“{}” fica fora da foto.", n));
        }
        Ok(p)
    };

    let corners = |v: Option<&Value>, n: &str| -> Result<[Pos2; 4], String> {
        let arr = v.and_then(Value::as_array).filter(|a| a.len() == 4).ok_or_else(|| {
            trn("“{}” precisa ter {} itens.", &[n.to_string(), "4".into()])
        })?;
        let q = [point(Some(&arr[0]), n)?, point(Some(&arr[1]), n)?, point(Some(&arr[2]), n)?, point(Some(&arr[3]), n)?];
        if !quad::fits(&q) {
            return Err(tr1("Os cantos de “{}” precisam formar um quadro, nesta ordem: em cima à esquerda, em cima à direita, embaixo à direita, embaixo à esquerda.", n));
        }
        Ok(q)
    };

    let d = r.object("record", true)?.unwrap();
    let c = point(d.j.get("center"), &format!("{}.center", d.at))?;
    let mut disc = Disc {
        cx: c.x,
        cy: c.y,
        a: (d.number("width", 0.0..=1e5)? * z) as f32,
        b: (d.number("depth", 0.0..=1e5)? * z) as f32,
        d: (d.number("skew", -1e5..=1e5)? * z) as f32,
        k: d.number("perspective", -0.05..=0.4)? as f32,
        e: (d.number("rise", 0.0..=1e5)? * z) as f32,
        k2: d.number("riseShrink", 0.0..=0.4)? as f32,
        painted: d.flag("painted", false)?,
        pin: None,
    };
    if !(disc.a >= w_f * 0.02 && disc.a <= w_f * 0.45 && disc.b >= disc.a * 0.03 && disc.b <= disc.a * 2. && disc.d.abs() <= disc.a && disc.e <= disc.a * 2.) {
        return Err(tr1("O disco (“{}”) está pequeno, grande ou torto demais para esta foto.", &d.at));
    }
    if let Some(pv) = d.j.get("pin") {
        let pn = format!("{}.pin", d.at);
        let l: Vec<f32> = parse_list(Some(pv), 4, &pn)?.into_iter().map(|x| (x * z) as f32).collect();
        if !(l[2] > l[0] && l[3] > l[1] && l[2] - l[0] < disc.a * 0.3 && l[3] - l[1] < disc.a * 0.5 && bounds.contains(pos2(l[0], l[1]))) {
            return Err(tr1("“{}” está no formato errado.", &pn));
        }
        disc.pin = Some(Rect::from_min_max(pos2(l[0], l[1]), pos2(l[2], l[3])));
    }

    let (mut arm_pos, mut post) = (None, false);
    if let Some(a) = r.object("arm", false)? {
        let p = point(a.j.get("base"), &format!("{}.base", a.at))?;
        post = a.flag("painted", false)?;
        if !disc.reaches(p) {
            return Err(tr1("O braço (“{}”) está perto ou longe demais do disco: ele não alcançaria a música.", &a.at));
        }
        arm_pos = Some(p);
    }

    let light = if r.j.contains_key("light") {
        Some(point(r.j.get("light"), &format!("{at}.light"))?)
    } else {
        None
    };

    let s = r.object("cover", true)?.unwrap();
    let sleeve = corners(s.j.get("corners"), &format!("{}.corners", s.at))?;
    let blank = s.flag("blank", true)?;
    let mut cut = Vec::new();
    if let Some(cv) = s.j.get("cut") {
        let cn = format!("{}.cut", s.at);
        let arr = cv.as_array().filter(|a| a.len() <= 400).ok_or_else(|| tr1("“{}” está no formato errado.", &cn))?;
        for (i, item) in arr.iter().enumerate() {
            let nm = format!("{cn}[{i}]");
            let x = item.as_array().ok_or_else(|| tr1("“{}” está no formato errado.", &nm))?;
            let k = x.first().and_then(Value::as_str).ok_or_else(|| tr1("“{}” está no formato errado.", &nm))?;
            let count = match k { "M" | "L" => 2, "Q" => 4, _ => return Err(tr1("“{}” está no formato errado.", &nm)) };
            if i == 0 && k != "M" {
                return Err(tr1("“{}” está no formato errado.", &nm));
            }
            if x.len() != count + 1 {
                return Err(trn("“{}” precisa ter {} itens.", &[nm, count.to_string()]));
            }
            let mut vals = Vec::with_capacity(count);
            for v in &x[1..] {
                let f = (parse_num(v, &nm)? * z) as f32;
                if f.abs() >= 6000. {
                    return Err(tr1("“{}” fica fora da foto.", &nm));
                }
                vals.push(f);
            }
            cut.push(if count == 2 {
                Stroke { kind: k.chars().next().unwrap(), to: pos2(vals[0], vals[1]), by: Pos2::ZERO }
            } else {
                Stroke::q(pos2(vals[0], vals[1]), pos2(vals[2], vals[3]))
            });
        }
    }

    let (mut shelf, mut shelf_blank, mut float) = (Vec::new(), true, false);
    if let Some(sh) = r.object("shelf", false)? {
        let cn = format!("{}.covers", sh.at);
        let arr = sh.j.get("covers").and_then(Value::as_array).filter(|a| a.len() <= 8).ok_or_else(|| {
            trn("“{}” aceita até {} itens.", &[cn.clone(), "8".into()])
        })?;
        for (i, item) in arr.iter().enumerate() {
            shelf.push(corners(Some(item), &format!("{cn}[{i}]"))?);
        }
        shelf_blank = sh.flag("blank", true)?;
        float = sh.flag("float", false)?;
    }

    let lyrics = if r.j.contains_key("lyrics") {
        let ln = format!("{at}.lyrics");
        let l: Vec<f32> = parse_list(r.j.get("lyrics"), 4, &ln)?.into_iter().map(|x| (x * z) as f32).collect();
        let b = Rect::from_min_size(pos2(l[0], l[1]), vec2(l[2], l[3]));
        if !(l[2] >= 120. && l[3] >= 60. && bounds.contains_rect(b)) {
            return Err(tr1("“{}” é pequeno demais ou fica fora da foto.", &ln));
        }
        Some(b)
    } else {
        None
    };

    let mut front = Vec::new();
    if let Some(f) = r.object("front", false)? {
        if let Some(pv) = f.j.get("paths") {
            let pn = format!("{}.paths", f.at);
            let arr = pv.as_array().filter(|a| a.len() <= 12).ok_or_else(|| {
                trn("“{}” aceita até {} itens.", &[pn.clone(), "12".into()])
            })?;
            for (i, item) in arr.iter().enumerate() {
                let iname = format!("{pn}[{i}]");
                let pts = item.as_array().filter(|a| (3..=300).contains(&a.len())).ok_or_else(|| {
                    tr1("“{}” precisa ter de 3 a 300 pontos.", &iname)
                })?;
                let mut poly = Vec::with_capacity(pts.len());
                for pt in pts {
                    poly.push(point(Some(pt), &iname)?);
                }
                front.push(poly);
            }
        }
    }

    Ok(Layout {
        image,
        h: h_norm,
        tall,
        disc,
        arm: arm_pos,
        post,
        light,
        sleeve,
        blank,
        cut,
        shelf,
        shelf_blank,
        float,
        lyrics,
        front,
        mask,
    })
}

// MARK: - Safe file reading (blocks symlinks, FIFOs, directories, devices)

pub fn slurp(path: &Path, most: usize, name: &str) -> Result<Option<Vec<u8>>, String> {
    #[cfg(unix)]
    {
        use std::os::unix::{fs::FileTypeExt, io::FromRawFd};
        let cpath = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| tr1("“{}” não é um arquivo comum.", name))?;
        let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK) };
        if fd < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ELOOP) {
                return Err(tr1("O tema tem um atalho no lugar de um arquivo (“{}”).", name));
            }
            if err.kind() == std::io::ErrorKind::NotFound {
                return Ok(None);
            }
            return Err(tr1("“{}” não é um arquivo comum.", name));
        }
        let mut f = unsafe { fs::File::from_raw_fd(fd) };
        let meta = f.metadata().map_err(|_| tr1("“{}” não é um arquivo comum.", name))?;
        let ft = meta.file_type();
        if !ft.is_file() || ft.is_fifo() || ft.is_socket() || ft.is_char_device() || ft.is_block_device() {
            return Err(tr1("“{}” não é um arquivo comum.", name));
        }
        if meta.len() > most as u64 {
            return Err(trn("“{}” passa de {} MB.", &[name.to_string(), (most >> 20).max(1).to_string()]));
        }
        let mut buf = Vec::with_capacity((meta.len() as usize).min(most));
        (&mut f).take((most + 1) as u64).read_to_end(&mut buf).map_err(|_| tr1("“{}” está corrompido.", name))?;
        if buf.len() > most {
            return Err(trn("“{}” passa de {} MB.", &[name.to_string(), (most >> 20).max(1).to_string()]));
        }
        Ok(Some(buf))
    }

    #[cfg(windows)]
    {
        use std::os::windows::{ffi::OsStrExt, io::FromRawHandle};
        use windows::Win32::{Foundation::*, Storage::FileSystem::*};
        use windows::core::PCWSTR;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        unsafe {
            let h = CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_ATTRIBUTE_NORMAL,
                None,
            );
            let h = match h {
                Ok(h) => h,
                Err(_) => {
                    let e = GetLastError();
                    if e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND {
                        return Ok(None);
                    }
                    return Err(tr1("“{}” não é um arquivo comum.", name));
                }
            };
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            if GetFileInformationByHandle(h, &mut info).is_err() {
                let _ = CloseHandle(h);
                return Err(tr1("“{}” não é um arquivo comum.", name));
            }
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                let _ = CloseHandle(h);
                return Err(tr1("O tema tem um atalho no lugar de um arquivo (“{}”).", name));
            }
            if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 || GetFileType(h) != FILE_TYPE_DISK {
                let _ = CloseHandle(h);
                return Err(tr1("“{}” não é um arquivo comum.", name));
            }
            let size = ((info.nFileSizeHigh as u64) << 32) | (info.nFileSizeLow as u64);
            if size > most as u64 {
                let _ = CloseHandle(h);
                return Err(trn("“{}” passa de {} MB.", &[name.to_string(), (most >> 20).max(1).to_string()]));
            }
            let mut f = fs::File::from_raw_handle(h.0 as _);
            let mut buf = Vec::with_capacity((size as usize).min(most));
            (&mut f).take((most + 1) as u64).read_to_end(&mut buf).map_err(|_| tr1("“{}” está corrompido.", name))?;
            if buf.len() > most {
                return Err(trn("“{}” passa de {} MB.", &[name.to_string(), (most >> 20).max(1).to_string()]));
            }
            Ok(Some(buf))
        }
    }
}

// MARK: - Image validation, safe decoding & import (port of `Picture` in `ThemeFile.swift`)

fn image_limits() -> Limits {
    let mut lim = Limits::default();
    lim.max_image_width = Some(PIC_SIDE);
    lim.max_image_height = Some(PIC_SIDE);
    lim.max_alloc = Some(256 << 20);
    lim
}

/// Validates an image's format, header dimensions, animation, alpha and completeness before allocating full memory.
pub fn check_picture(data: &[u8], name: &str, clear: bool) -> Result<(u32, u32), String> {
    if data.is_empty() {
        return Err(tr1("“{}” não é uma imagem JPG, PNG ou WebP.", name));
    }
    let fmt = image::guess_format(data).map_err(|_| tr1("“{}” não é uma imagem JPG, PNG ou WebP.", name))?;
    if !matches!(fmt, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) {
        return Err(tr1("“{}” não é uma imagem JPG, PNG ou WebP.", name));
    }

    // Header check before decoding pixels
    let (w, h, has_alpha, animated) = match fmt {
        ImageFormat::Png => {
            let dec = image::codecs::png::PngDecoder::new(Cursor::new(data))
                .map_err(|_| tr1("“{}” está corrompido.", name))?;
            let (w, h) = dec.dimensions();
            let alpha = dec.color_type().has_alpha();
            let anim = dec.is_apng().unwrap_or(false);
            (w, h, alpha, anim)
        }
        ImageFormat::WebP => {
            let dec = image::codecs::webp::WebPDecoder::new(Cursor::new(data))
                .map_err(|_| tr1("“{}” está corrompido.", name))?;
            let (w, h) = dec.dimensions();
            let alpha = dec.color_type().has_alpha();
            let anim = dec.has_animation();
            (w, h, alpha, anim)
        }
        ImageFormat::Jpeg => {
            let dec = image::codecs::jpeg::JpegDecoder::new(Cursor::new(data))
                .map_err(|_| tr1("“{}” está corrompido.", name))?;
            let (w, h) = dec.dimensions();
            (w, h, false, false)
        }
        _ => unreachable!(),
    };

    if animated {
        return Err(tr1("“{}” é uma animação. O tema precisa de uma imagem parada.", name));
    }
    if w == 0 || h == 0 {
        return Err(tr1("“{}” está corrompido.", name));
    }
    if w > PIC_SIDE || h > PIC_SIDE || (w as u64) * (h as u64) > PIC_AREA {
        return Err(trn(
            "“{}” é grande demais: {} por {} pixels. O limite é {} milhões de pixels.",
            &[name.to_string(), w.to_string(), h.to_string(), (PIC_AREA / 1_000_000).to_string()],
        ));
    }
    if w.min(h) < 480 {
        return Err(trn(
            "“{}” é pequena demais: {} por {} pixels. O lado menor precisa de pelo menos 480.",
            &[name.to_string(), w.to_string(), h.to_string()],
        ));
    }
    if clear && !has_alpha {
        return Err(tr1("“{}” precisa ter fundo transparente: só o que fica na frente aparece pintado.", name));
    }

    // Full decode check so truncated/corrupt files are caught immediately
    let mut reader = ImageReader::with_format(Cursor::new(data), fmt);
    reader.limits(image_limits());
    reader.decode().map_err(|_| tr1("“{}” está corrompido.", name))?;
    Ok((w, h))
}

/// Safely decodes an image file from disk (checking size limits first).
pub fn open_picture(path: &Path) -> Option<image::DynamicImage> {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let data = slurp(path, crate::zip::EACH, name).ok()??;
    decode_picture(&data)
}

/// Safely decodes an image from bytes (checking size limits first).
pub fn decode_picture(data: &[u8]) -> Option<image::DynamicImage> {
    let fmt = image::guess_format(data).ok()?;
    if !matches!(fmt, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), fmt);
    reader.limits(image_limits());
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > PIC_SIDE || h > PIC_SIDE || (w as u64) * (h as u64) > PIC_AREA {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), fmt);
    reader.limits(image_limits());
    reader.decode().ok()
}

/// Imports any supported image for the editor: applies EXIF orientation, caps at 3840px, flattens alpha onto black, strips metadata, encodes JPEG 90%.
pub fn bring_picture(data: &[u8]) -> Result<(Vec<u8>, Pixels), String> {
    let fmt = image::guess_format(data).map_err(|_| tr("Não consegui abrir essa imagem.").to_string())?;
    let mut reader = ImageReader::with_format(Cursor::new(data), fmt);
    let mut lim = Limits::default();
    lim.max_image_width = Some(20000);
    lim.max_image_height = Some(20000);
    lim.max_alloc = Some(512 << 20);
    reader.limits(lim.clone());
    let (w, h) = reader.into_dimensions().map_err(|_| tr("Não consegui abrir essa imagem.").to_string())?;
    if (w as u64) * (h as u64) > 120_000_000 {
        return Err(tr("Essa imagem é grande demais.").to_string());
    }
    if w.min(h) < 480 {
        return Err(trn(
            "“{}” é pequena demais: {} por {} pixels. O lado menor precisa de pelo menos 480.",
            &[tr("A foto").to_string(), w.to_string(), h.to_string()],
        ));
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), fmt);
    reader.limits(lim);
    let mut dec = reader.into_decoder().map_err(|_| tr("Não consegui abrir essa imagem.").to_string())?;
    let orient = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).map_err(|_| tr("Não consegui abrir essa imagem.").to_string())?;
    img.apply_orientation(orient);

    let (iw, ih) = (img.width(), img.height());
    if iw.max(ih) > 3840 {
        let s = 3840.0 / iw.max(ih) as f64;
        let nw = (iw as f64 * s).round().max(1.0) as u32;
        let nh = (ih as f64 * s).round().max(1.0) as u32;
        img = img.resize_exact(nw, nh, image::imageops::FilterType::CatmullRom);
    }

    // Flatten onto black (matching Mac's `Picture.bring`)
    let rgba = img.into_rgba8();
    let (rw, rh) = rgba.dimensions();
    let mut flat = image::RgbaImage::new(rw, rh);
    for (dst, src) in flat.pixels_mut().zip(rgba.pixels()) {
        let a = src[3] as u16;
        *dst = image::Rgba([
            (src[0] as u16 * a / 255) as u8,
            (src[1] as u16 * a / 255) as u8,
            (src[2] as u16 * a / 255) as u8,
            255,
        ]);
    }
    let jpeg = encode_jpeg(&flat)?;
    Ok((jpeg, Arc::new(flat)))
}

pub fn encode_jpeg(img: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).into_rgb8();
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    enc.encode_image(&rgb).map_err(|_| tr("Não consegui gravar a imagem.").to_string())?;
    Ok(out)
}

pub fn encode_png(img: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(enc, img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)
        .map_err(|_| tr("Não consegui gravar a imagem.").to_string())?;
    Ok(out)
}
