//! Camera measured on the photos (built-in or from a `.disckotheme`): everything here is in pixels of the image.
use std::sync::{Arc, LazyLock};

use egui::{Pos2, Rect, Vec2, epaint::MarginF32, pos2, vec2};

use crate::{
    arm,
    pack::{Layout, Pack, quad},
    paint::{Rgb, hex},
};

/// Extra properties that only exist on outside/stock `.disckotheme` packages.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub lamp_color: Option<Rgb>,
    pub ink_color: Option<Rgb>,
    pub cut: Vec<Vec<Pos2>>,
    pub front: Vec<Vec<Pos2>>,
    pub mask: Option<String>,
    pub paper: bool,
    pub shelf_paper: bool,
    pub vinyl: bool,
    pub has_arm: bool,
    pub post: bool,
    pub has_light: bool,
    pub steel: bool,
    pub float: bool,
    pub cover_shade: (Rgb, f32),
}

/// A point (X,Z) of the record (radius 1) at height h falls on
///   x = cx + (aX + dZ)/w ;  y = cy + (bZ - e h)/w ;  w = 1 - kZ - k2 h
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub size: Vec2,
    pub cx: f32,
    pub cy: f32,
    pub a: f32,
    pub b: f32,
    pub d: f32,
    pub k: f32,
    pub e: f32,
    pub k2: f32,
    /// Hole the arm goes through, and the lamp.
    pub hole: Pos2,
    pub lamp: Pos2,
    /// Center pin.
    pub pin: Rect,
    pub sleeve: [Pos2; 4],
    pub shelf: Vec<[Pos2; 4]>,
    /// Free stretch of wall, where the lyrics go.
    pub wall: Option<Rect>,
    pub tall: bool,
    /// Present only for `.disckotheme` packages (including stock themes Treehouse & Spaceship).
    pub own: Option<Own>,
}

const fn q4(v: [f32; 8]) -> [Pos2; 4] {
    [pos2(v[0], v[1]), pos2(v[2], v[3]), pos2(v[4], v[5]), pos2(v[6], v[7])]
}
const fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect { min: pos2(x0, y0), max: pos2(x1, y1) }
}

pub static WIDE: LazyLock<Arc<Camera>> = LazyLock::new(|| {
    Arc::new(Camera {
        size: vec2(2720., 1530.),
        cx: 970., cy: 1134., a: 299.3, b: 90., d: -38.5, k: 0.099, e: 285., k2: 0.031,
        hole: pos2(1327., 1070.),
        lamp: pos2(410., 900.),
        pin: rect(962.2, 1112., 977.9, 1134.7),
        sleeve: q4([1502., 617., 2099.5, 616.5, 2106.5, 1219., 1504., 1220.]),
        shelf: vec![
            q4([692.7, 145., 994.4, 144.5, 993.2, 427., 689.3, 427.]),
            q4([1037.6, 145., 1339., 145., 1339., 427., 1035.8, 427.]),
            q4([1381.6, 144.5, 1683.5, 144.5, 1685.6, 427., 1383.6, 427.]),
            q4([1728.1, 144.5, 2029.8, 144.5, 2034., 427., 1730.8, 427.]),
        ],
        wall: Some(rect(690., 548., 1450., 948.)),
        tall: false,
        own: None,
    })
});

pub static TALL: LazyLock<Arc<Camera>> = LazyLock::new(|| {
    Arc::new(Camera {
        size: vec2(1530., 2720.),
        cx: 697., cy: 1917., a: 364.3, b: 127.4, d: -26., k: 0.136, e: 341., k2: 0.051,
        hole: pos2(1117., 1832.5),
        lamp: pos2(190., 1560.),
        pin: rect(688.2, 1890.5, 706.5, 1918.5),
        sleeve: q4([753., 1216., 1441.5, 1215.5, 1445.5, 1911., 754., 1911.]),
        shelf: vec![
            q4([195.4, 564.5, 545.6, 563.5, 545., 893., 193.3, 893.]),
            q4([593., 564.5, 940.4, 563.5, 942.4, 893., 593., 893.]),
            q4([989.7, 563.5, 1338.4, 563.5, 1340.8, 893., 991.7, 893.]),
        ],
        wall: Some(rect(197., 955., 1337., 1190.)),
        tall: true,
        own: None,
    })
});

impl Camera {
    pub fn of(size: Vec2) -> Arc<Camera> {
        if size.y > size.x { Arc::clone(&TALL) } else { Arc::clone(&WIDE) }
    }

    /// Builds a runtime `Camera` from a `.disckotheme` layout + pack (port of `Layout.camera` in `Geometry.swift`).
    pub fn from_layout(l: &Layout, p: &Pack) -> Arc<Camera> {
        let d = &l.disc;
        let w = d.a * 0.026;
        let ph = (d.e * 0.08).max(w * 1.4);
        let pin = d.pin.unwrap_or_else(|| Rect::from_min_size(pos2(d.cx - w, d.cy - ph), vec2(2. * w, ph + 1.)));
        let hole = l.arm.unwrap_or_else(|| d.at(1.12, -0.62, arm::H));
        let lamp = l.light.unwrap_or_else(|| pos2(l.w() * 0.15, l.h * 0.5));
        Arc::new(Camera {
            size: l.size(),
            cx: d.cx, cy: d.cy, a: d.a, b: d.b, d: d.d, k: d.k, e: d.e, k2: d.k2,
            hole,
            lamp,
            pin,
            sleeve: l.sleeve,
            shelf: l.shelf.clone(),
            wall: l.lyrics,
            tall: l.tall,
            own: Some(Own {
                lamp_color: p.light.map(hex),
                ink_color: p.ink.map(hex),
                cut: l.cut_polygons(),
                front: l.front.clone(),
                mask: l.mask.clone(),
                paper: l.blank,
                shelf_paper: l.shelf_blank,
                vinyl: d.painted,
                has_arm: l.arm.is_some(),
                post: l.post,
                has_light: l.light.is_some(),
                steel: d.pin.is_none(),
                float: l.float,
                cover_shade: p.cover_shade(),
            }),
        })
    }

    pub fn at(&self, x: f32, z: f32, h: f32) -> Pos2 {
        let w = 1. - self.k * z - self.k2 * h;
        pos2(self.cx + (self.a * x + self.d * z) / w, self.cy + (self.b * z - self.e * h) / w)
    }

    /// The photo covers the whole screen: scale and corner, in the unit of `size`.
    pub fn fit(&self, size: Vec2) -> (f32, Vec2) {
        let k = (size.x / self.size.x).max(size.y / self.size.y);
        let mut o = vec2((size.x - self.size.x * k) / 2., (size.y - self.size.y * k) * 0.62);
        // Landscape photo in a portrait window (or vice versa): center on record + cover so both stay visible.
        if self.own.is_some() && self.tall != (size.y > size.x) {
            let mut pts = self.sleeve.to_vec();
            pts.push(self.at(-1., 0., 0.));
            pts.push(self.at(1., 0., 0.));
            let b = quad::bbox(&pts);
            o = vec2(
                (size.x / 2. - b.center().x * k).clamp((size.x - self.size.x * k).min(0.), 0.),
                (size.y / 2. - b.center().y * k).clamp((size.y - self.size.y * k).min(0.), 0.),
            );
        }
        (k, o)
    }

    /// The same, with the photo slid until record, cover and lyrics come out from under what covers the edges. Never leaves an empty edge.
    pub fn fit_clear(&self, size: Vec2, clear: MarginF32) -> (f32, Vec2) {
        let (k, o) = self.fit(size);
        if clear == MarginF32::ZERO {
            return (k, o);
        }
        let slide = |o: f32, lo: f32, hi: f32, a: f32, z: f32, slack: f32| {
            let to = if hi - lo > z - a { (a + z - lo - hi) / 2. } else { o.max(a - lo).min(z - hi) };
            to.max(slack).min(0.)
        };
        let mut b = self.disc();
        if let Some(w) = self.wall {
            b = b.union(w);
        }
        let b = self.sleeve.iter().fold(b, |r, p| r.union(Rect::from_min_max(*p, *p))) * k;
        let left = size - self.size * k;
        (
            k,
            vec2(
                slide(o.x, b.left(), b.right(), clear.left, size.x - clear.right, left.x),
                slide(o.y, b.top(), b.bottom(), clear.top, size.y - clear.bottom, left.y),
            ),
        )
    }

    /// The record's ellipse in the photo, to know what is on top of it.
    pub fn disc(&self) -> Rect {
        rect(self.at(-1., 0., 0.).x, self.at(0., -1., 0.).y, self.at(1., 0., 0.).x, self.at(0., 1., 0.).y)
    }

    /// Center of the record's plane and the two axes (radius 1) in the photo.
    pub fn plane(&self) -> (Pos2, Vec2, Vec2) {
        const R: f32 = 0.345;
        let (a, b, c, e) = (self.at(-R, 0., 0.), self.at(R, 0., 0.), self.at(0., -R, 0.), self.at(0., R, 0.));
        (c + (e - c) / 2., (b - a) / (2. * R), (e - c) / (2. * R))
    }

    /// Cutout polygons that pass in front of the cover (custom `cover.cut` or built-in portrait foreground).
    pub fn front_polys(&self) -> Vec<Vec<Pos2>> {
        if let Some(own) = &self.own {
            return own.cut.clone();
        }
        if !self.tall {
            return Vec::new();
        }
        let mut p = vec![pos2(600., 1990.)];
        p.extend((0..=40).map(|i| {
            let t = -0.25 + i as f32 / 40. * 1.15;
            self.at(t.sin(), -t.cos(), 0.)
        }));
        let curve = |p: &mut Vec<Pos2>, c: Pos2, to: Pos2| {
            let from = p[p.len() - 1];
            p.extend((1..=8).map(|i| {
                let t = i as f32 / 8.;
                from.lerp(c, t).lerp(c.lerp(to, t), t)
            }));
        };
        p.extend([pos2(1000., 1838.), pos2(1074., 1838.), pos2(1074., 1788.)]);
        curve(&mut p, pos2(1075., 1773.), pos2(1112., 1773.));
        curve(&mut p, pos2(1150., 1773.), pos2(1151., 1788.));
        p.extend([pos2(1151., 1838.), pos2(1172., 1838.)]);
        curve(&mut p, pos2(1216., 1839.), pos2(1230., 1862.));
        p.push(pos2(1266., 1990.));
        vec![p]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn photo_always_covers_the_screen() {
        for s in [vec2(1440., 900.), vec2(1024., 640.), vec2(3440., 1440.), vec2(1080., 1920.), vec2(500., 501.), vec2(900., 900.)] {
            let c = Camera::of(s);
            let (k, o) = c.fit(s);
            assert!(o.x <= 0.01 && o.y <= 0.01 && o.x + c.size.x * k >= s.x - 0.01 && o.y + c.size.y * k >= s.y - 0.01, "{s:?}");
        }
    }
    #[test]
    fn wallpaper_avoids_the_taskbar() {
        let bar = |left, right, top, bottom| MarginF32 { left, right, top, bottom };
        for (s, m) in [
            (vec2(5120., 1440.), bar(0., 0., 0., 96.)),
            (vec2(1280., 1024.), bar(140., 0., 0., 0.)),
            (vec2(1280., 1024.), bar(0., 140., 0., 0.)),
            (vec2(1920., 1080.), bar(0., 0., 0., 48.)),
            (vec2(1080., 1920.), bar(0., 0., 0., 48.)),
        ] {
            let c = Camera::of(s);
            let (k, o) = c.fit_clear(s, m);
            assert!(o.x <= 0.01 && o.y <= 0.01 && o.x + c.size.x * k >= s.x - 0.01 && o.y + c.size.y * k >= s.y - 0.01, "{s:?}");
            let d = (c.disc() * k).translate(o);
            assert!(d.left() >= m.left && d.right() <= s.x - m.right && d.bottom() <= s.y - m.bottom, "{s:?} {d:?}");
            assert_eq!(c.fit_clear(s, MarginF32::ZERO), c.fit(s));
        }
    }
    #[test]
    fn record_center_sits_on_the_pin() {
        for c in [&*WIDE, &*TALL] {
            let p = c.at(0., 0., 0.);
            assert!((p.x - c.pin.center().x).abs() < 2. && (p.y - c.pin.bottom()).abs() < 2.);
            let (m, x, z) = c.plane();
            assert!((m - p).length() < 4. && x.x > c.a * 0.98 && z.y > c.b * 0.98);
            assert!(c.disc().contains(p));
        }
    }
}
