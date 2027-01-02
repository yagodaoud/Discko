//! Whole-photo extension and edge/vinyl auto-fitting. Port of `mac/Fit.swift`.
use std::sync::Arc;

use base::Pixels;
use egui::{Pos2, Rect, Vec2, pos2, vec2};

use crate::{
    arm,
    camera::{TALL, WIDE},
    colors::PixelsBuf,
    pack::{Disc, Layout, Oval, quad},
    paint::{Raw, resample},
};

/// Height that fits whole on 16:10 / laptop screens (1.54). On 16:9 monitors only the extension is cropped.
pub const SCREEN_H: f32 = 1770.;
/// Fraction of the extension added above (matches the room's 0.62 framing).
pub const ABOVE: f32 = 0.62;

impl Layout {
    pub fn is_short(&self) -> bool {
        !self.tall && self.mask.is_none() && self.h < 1700. && self.h >= 1100.
    }

    pub fn shift(&mut self, y: f32) {
        let m = |p: Pos2| pos2(p.x, p.y + y);
        self.disc.cy += y;
        self.disc.pin = self.disc.pin.map(|r| r.translate(vec2(0., y)));
        self.arm = self.arm.map(m);
        self.light = self.light.map(m);
        self.sleeve = self.sleeve.map(m);
        for q in &mut self.shelf {
            *q = q.map(m);
        }
        self.lyrics = self.lyrics.map(|r| r.translate(vec2(0., y)));
        for poly in &mut self.front {
            for pt in poly {
                *pt = m(*pt);
            }
        }
        for s in &mut self.cut {
            s.to = m(s.to);
            if s.kind == 'Q' {
                s.by = m(s.by);
            }
        }
    }

    /// Extends top and bottom by stretching only the empty edge strips (ceiling/wall/tabletop).
    pub fn whole(&self, img: &image::RgbaImage) -> Option<(Layout, Pixels)> {
        if !self.is_short() {
            return None;
        }
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let k = iw / self.w();
        let add = ((SCREEN_H - self.h) * ABOVE * k).round();
        let under = ((SCREEN_H - self.h) * k).round() - add;
        let mut ys: Vec<f32> = self
            .shelf
            .iter()
            .flat_map(|q| q.iter().map(|p| p.y))
            .chain(self.sleeve.iter().map(|p| p.y))
            .chain(self.front.iter().flat_map(|poly| poly.iter().map(|p| p.y)))
            .collect();
        if let Some(lt) = self.light {
            ys.push(lt.y - self.w() * 0.04);
            ys.push(lt.y + self.w() * 0.04);
        }
        let min_y = ys.iter().copied().fold(self.h, f32::min);
        let max_y = ys.iter().copied().fold(0.0f32, f32::max).max(self.disc.cy + self.disc.b);
        let top = ((min_y - 12.).clamp(24., 90.) * k).round();
        let end = ((self.h - max_y - 12.).clamp(24., 90.) * k).round();

        let out_w = img.width() as usize;
        let add_u = add.max(0.) as usize;
        let under_u = under.max(0.) as usize;
        let out_h = img.height() as usize + add_u + under_u;
        let top_u = (top as usize).min(img.height() as usize);
        let end_u = (end as usize).min(img.height() as usize - top_u);
        let mid_src_h = img.height() as usize - top_u - end_u;

        let raw = Raw { px: img.as_raw(), w: out_w, h: img.height() as usize, ch: 4 };
        let top_px = resample(&raw, Rect::from_min_size(Pos2::ZERO, vec2(iw, top)), out_w, top_u + add_u);
        let end_px = resample(&raw, Rect::from_min_size(pos2(0., ih - end), vec2(iw, end)), out_w, end_u + under_u);

        let mut out_raw = vec![0u8; out_w * out_h * 4];
        let copy_c32 = |dst: &mut [u8], y_start: usize, src: &[egui::Color32]| {
            for (i, c) in src.iter().enumerate() {
                let off = (y_start * out_w + i) * 4;
                let a = c.to_srgba_unmultiplied();
                dst[off..off + 4].copy_from_slice(&[a[0], a[1], a[2], 255]);
            }
        };
        copy_c32(&mut out_raw, 0, &top_px);
        // Copy middle intact
        let src_start = top_u * out_w * 4;
        let src_end = (top_u + mid_src_h) * out_w * 4;
        let dst_start = (top_u + add_u) * out_w * 4;
        out_raw[dst_start..dst_start + (src_end - src_start)].copy_from_slice(&img.as_raw()[src_start..src_end]);
        copy_c32(&mut out_raw, top_u + add_u + mid_src_h, &end_px);

        let out_img = image::RgbaImage::from_raw(out_w as u32, out_h as u32, out_raw)?;
        let mut l = self.clone();
        l.h = out_h as f32 / k;
        l.shift(add / k);
        Some((l, Arc::new(out_img)))
    }

    /// Guide positions mapped onto a photo of any aspect ratio.
    pub fn fresh(size: Vec2) -> Layout {
        let tall = size.y > size.x;
        let mut l = Layout::from_camera(if tall { &*TALL } else { &*WIDE }, if tall { "tall.jpg" } else { "wide.jpg" });
        let h = (l.w() * size.y / size.x * 100.).round() / 100.;
        let s = (h / l.h).min(1.);
        let dx = l.w() * (1. - s) / 2.;
        let dy = (h - l.h * s) * 0.62;
        l = l.moved(|p| pos2(p.x * s + dx, p.y * s + dy));
        l.disc.a *= s;
        l.disc.b *= s;
        l.disc.d *= s;
        l.disc.e *= s;
        l.disc.pin = None;
        l.h = h;
        l.cut.clear();
        l.crop();
        l
    }

    pub fn moved(&self, f: impl Fn(Pos2) -> Pos2) -> Layout {
        let mut l = self.clone();
        let c = f(pos2(l.disc.cx, l.disc.cy));
        l.disc.cx = c.x;
        l.disc.cy = c.y;
        l.arm = l.arm.map(&f);
        l.light = l.light.map(&f);
        l.sleeve = l.sleeve.map(&f);
        for q in &mut l.shelf {
            *q = q.map(&f);
        }
        for poly in &mut l.front {
            for pt in poly {
                *pt = f(*pt);
            }
        }
        l.lyrics = l.lyrics.map(|r| {
            let a = f(r.min);
            let b = f(r.max);
            Rect::from_min_max(a, b)
        });
        l
    }

    /// Looks at the photo and snaps paper covers and vinyl if present; otherwise marks vinyl/post to be painted by the app.
    pub fn sense(&mut self, img: &image::RgbaImage) {
        let Some(s) = Sense::new(img, self) else { return };
        if let Some(q) = s.snap_quad(&self.sleeve) && s.paper(&q) {
            self.sleeve = q;
            self.blank = true;
        } else {
            self.blank = s.paper(&self.sleeve);
        }
        let near: Vec<[Pos2; 4]> = self.shelf.iter().map(|q| s.snap_quad(q).unwrap_or(*q)).collect();
        let papers = near.iter().filter(|q| s.paper(q)).count();
        if !self.shelf.is_empty() {
            self.shelf_blank = papers * 2 > self.shelf.len();
            if self.shelf_blank {
                self.shelf = near;
            }
        }
        if s.vinyl(&self.disc) {
            self.disc.painted = false;
            self.fit(&s);
        } else {
            self.disc.painted = true;
            self.post = true;
        }
        self.crop();
    }

    /// Snaps the record to the vinyl edge and brings the arm base along.
    pub fn fit(&mut self, s: &Sense) {
        let Some(o) = s.snap_oval(self.disc.oval()) else { return };
        self.turn(Disc::from_oval(o, s.pin(o), self.size(), self.disc.painted));
    }

    /// Updates the disc while keeping the arm base in the same position relative to the disc.
    pub fn turn(&mut self, d: Disc) {
        let rel = self.arm.map(|a| self.disc.plane(a, arm::H));
        self.disc = d;
        if let Some(p) = rel {
            self.arm = Some(d.pull(d.at(p.x, p.y, arm::H)));
        }
    }

    /// Same constraints required when reading `theme.json`.
    pub fn sane(&self) -> bool {
        let b = Rect::from_min_size(Pos2::ZERO, self.size()).expand2(vec2(self.w() * 0.1, self.h * 0.1));
        let d = &self.disc;
        let quads_ok = self
            .shelf
            .iter()
            .chain(std::iter::once(&self.sleeve))
            .all(|q| quad::fits(q) && q.iter().all(|&p| b.contains(p)));
        let front_ok = self.front.iter().all(|poly| poly.len() >= 3 && poly.iter().all(|&p| b.contains(p)));
        let light_ok = self.light.map_or(true, |p| b.contains(p));
        let arm_ok = self.arm.map_or(true, |p| b.contains(p) && d.reaches(p));
        let lyrics_ok = self.lyrics.map_or(true, |r| r.width() >= 120. && r.height() >= 60. && b.contains_rect(r));
        let disc_ok = b.contains(pos2(d.cx, d.cy))
            && d.a >= self.w() * 0.02
            && d.a <= self.w() * 0.45
            && d.b >= d.a * 0.03
            && d.b <= d.a * 2.
            && d.d.abs() <= d.a
            && (0.0..=0.4).contains(&d.k2)
            && (-0.05..=0.4).contains(&d.k);
        quads_ok && front_ok && light_ok && arm_ok && lyrics_ok && disc_ok
    }

    /// Rounds coordinates to 2 decimals (4 for `k`/`k2`) so `theme.json` stays clean.
    pub fn tidy(&self) -> Layout {
        let r = |v: f32, n: f32| (v * n).round() / n;
        let mut l = self.moved(|p| pos2(r(p.x, 100.), r(p.y, 100.)));
        l.disc.a = r(self.disc.a, 100.);
        l.disc.b = r(self.disc.b, 100.);
        l.disc.d = r(self.disc.d, 100.);
        l.disc.e = r(self.disc.e, 100.);
        l.disc.k = r(self.disc.k, 1e4);
        l.disc.k2 = r(self.disc.k2, 1e4);
        l
    }

    /// Interpolates between two fits (for smooth marker glide animation).
    pub fn mix(a: &Layout, b: &Layout, t: f32) -> Layout {
        let n = |x: f32, y: f32| x + (y - x) * t;
        let pt = |x: Pos2, y: Pos2| pos2(n(x.x, y.x), n(x.y, y.y));
        let mut o = b.clone();
        o.disc.cx = n(a.disc.cx, b.disc.cx);
        o.disc.cy = n(a.disc.cy, b.disc.cy);
        o.disc.a = n(a.disc.a, b.disc.a);
        o.disc.b = n(a.disc.b, b.disc.b);
        o.disc.d = n(a.disc.d, b.disc.d);
        o.disc.k = n(a.disc.k, b.disc.k);
        if let (Some(x), Some(y)) = (a.arm, b.arm) {
            o.arm = Some(pt(x, y));
        }
        if let (Some(x), Some(y)) = (a.light, b.light) {
            o.light = Some(pt(x, y));
        }
        for i in 0..4 {
            o.sleeve[i] = pt(a.sleeve[i], b.sleeve[i]);
        }
        if !a.shelf.is_empty() {
            o.shelf = b
                .shelf
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let aq = a.shelf[i.min(a.shelf.len() - 1)];
                    std::array::from_fn(|j| pt(aq[j], q[j]))
                })
                .collect();
        }
        if let (Some(x), Some(y)) = (a.lyrics, b.lyrics) {
            o.lyrics = Some(Rect::from_min_size(
                pos2(n(x.min.x, y.min.x), n(x.min.y, y.min.y)),
                vec2(n(x.width(), y.width()), n(x.height(), y.height())),
            ));
        }
        o
    }
}

/// Brightness & saturation copy of the photo at 680px wide to find edges accurately.
pub struct Sense {
    w: usize,
    h: usize,
    z: f32,
    l: Vec<f32>,
    s: Vec<f32>,
    fine: Option<PixelsBuf>,
}

impl Sense {
    pub fn new(img: &image::RgbaImage, layout: &Layout) -> Option<Self> {
        let w = 680usize;
        let z = w as f32 / layout.w();
        let h = ((layout.h * z).round() as usize).max(1);
        let fine = PixelsBuf::new(img, layout.w(), 3840);
        let raw = Raw { px: img.as_raw(), w: img.width() as usize, h: img.height() as usize, ch: 4 };
        let px = resample(&raw, Rect::from_min_size(Pos2::ZERO, vec2(img.width() as f32, img.height() as f32)), w, h);
        let mut l = Vec::with_capacity(w * h);
        let mut s = Vec::with_capacity(w * h);
        for c in px {
            let [r, g, b, _] = c.to_srgba_unmultiplied();
            l.push((r as f32 * 0.3 + g as f32 * 0.59 + b as f32 * 0.11) / 255.);
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            s.push(if mx == 0 { 0. } else { (mx - mn) as f32 / mx as f32 });
        }
        Some(Self { w, h, z, l, s, fine })
    }

    fn at(&self, p: Pos2, v: &[f32]) -> f32 {
        let x = (p.x * self.z - 0.5).clamp(0., self.w as f32 - 1.001);
        let y = (p.y * self.z - 0.5).clamp(0., self.h as f32 - 1.001);
        let (i, j, u, t) = (x as usize, y as usize, x.fract(), y.fract());
        let k = j * self.w + i;
        let r = if i + 1 < self.w { 1 } else { 0 };
        let d = if j + 1 < self.h { self.w } else { 0 };
        (v[k] * (1. - u) + v[k + r] * u) * (1. - t) + (v[k + d] * (1. - u) + v[k + d + r] * u) * t
    }

    fn light(&self, p: Pos2) -> f32 {
        self.at(p, &self.l)
    }

    fn look(&self, q: &[Pos2; 4], from: f32, to: f32) -> (f32, f32, f32) {
        let Some(f) = quad::Warp::new(q) else { return (0., 0., 0.) };
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for i in 0..24 {
            for j in 0..24 {
                let u = (i as f32 + 0.5) / 12. - 1.;
                let v = (j as f32 + 0.5) / 12. - 1.;
                let m = u.abs().max(v.abs()) * to;
                if m < from {
                    continue;
                }
                let p = f.fwd(pos2((u * to + 1.) / 2., (v * to + 1.) / 2.));
                a.push(self.light(p));
                b.push(self.at(p, &self.s));
            }
        }
        let n = a.len().max(1) as f32;
        let mean = a.iter().sum::<f32>() / n;
        let sat = b.iter().sum::<f32>() / n;
        let dev = (a.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt();
        (mean, sat, dev)
    }

    /// Is there smooth, bright, colorless white paper here?
    pub fn paper(&self, q: &[Pos2; 4]) -> bool {
        let i = self.look(q, 0., 0.85);
        let o = self.look(q, 1.08, 1.2);
        i.0 > 0.3 && i.1 < 0.32 && i.2 < 0.1 && i.0 - o.0 > 0.06
    }

    /// Is there a dark vinyl with a lighter center label here?
    pub fn vinyl(&self, d: &Disc) -> bool {
        let ring = |r: f32| -> f32 {
            (0..48)
                .map(|i| {
                    let t = i as f32 / 24. * std::f32::consts::PI;
                    self.light(d.at(r * t.cos(), r * t.sin(), 0.))
                })
                .sum::<f32>()
                / 48.
        };
        let dark = (ring(0.6) + ring(0.75) + ring(0.88)) / 3.;
        dark < 0.24 && ring(0.2) - dark > 0.12
    }

    /// Snaps each side of a cover frame to the strongest edge nearby.
    pub fn snap_quad(&self, q: &[Pos2; 4]) -> Option<[Pos2; 4]> {
        let c = pos2(q.iter().map(|p| p.x).sum::<f32>() / 4., q.iter().map(|p| p.y).sum::<f32>() / 4.);
        let size = quad::size(q);
        let reach = size.x.min(size.y) * 0.16;
        let sign: f32 = if self.look(q, 0., 0.6).0 >= self.look(q, 1.15, 1.35).0 { 1. } else { -1. };
        let mut sides: Vec<(Pos2, Pos2)> = Vec::with_capacity(4);
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            let len = (b - a).length();
            if len < 1. {
                return None;
            }
            let mut n = vec2((b.y - a.y) / len, -(b.x - a.x) / len);
            if (a - c).dot(n) < 0. {
                n = -n;
            }
            let score = |u: f32, v: f32| -> f32 {
                let mut sum = 0.0f32;
                let e = 1.3 / self.z;
                for j in 0..22 {
                    let t = 0.12 + 0.76 * j as f32 / 21.;
                    let o = u + (v - u) * t;
                    let p = a.lerp(b, t) + n * o;
                    let diff = sign * (self.light(p - n * e) - self.light(p + n * e));
                    sum += diff.clamp(0., 0.35);
                }
                sum / 22. - ((u + v) * 0.5).abs() / reach * 0.012
            };
            let mut best = (score(0., 0.), 0.0f32, 0.0f32);
            let mut step = reach / 12.;
            let mut u = -reach;
            while u <= reach + 1e-4 {
                let mut v = (-reach).max(u - reach * 0.5);
                let v_max = reach.min(u + reach * 0.5);
                while v <= v_max + 1e-4 {
                    let s = score(u, v);
                    if s > best.0 {
                        best = (s, u, v);
                    }
                    v += step;
                }
                u += step;
            }
            for _ in 0..5 {
                step /= 2.;
                let m = best;
                for ix in -2..=2 {
                    for iy in -2..=2 {
                        let (uu, vv) = (m.1 + ix as f32 * step, m.2 + iy as f32 * step);
                        let s = score(uu, vv);
                        if s > best.0 {
                            best = (s, uu, vv);
                        }
                    }
                }
            }
            if best.0 <= 0.03 {
                return None;
            }
            sides.push((a + n * best.1, b + n * best.2));
        }
        let cross = |s: (Pos2, Pos2), t: (Pos2, Pos2)| -> Option<Pos2> {
            let (a, b) = (s.1 - s.0, t.1 - t.0);
            let d = a.x * b.y - a.y * b.x;
            if d.abs() <= 1. {
                return None;
            }
            let k = ((t.0.x - s.0.x) * b.y - (t.0.y - s.0.y) * b.x) / d;
            Some(s.0 + a * k)
        };
        let build = |sides: &[(Pos2, Pos2)]| -> Option<[Pos2; 4]> {
            let mut out = [Pos2::ZERO; 4];
            for i in 0..4 {
                out[i] = cross(sides[(i + 3) % 4], sides[i])?;
            }
            quad::fits(&out).then_some(out)
        };
        let mut out = build(&sides)?;
        let new_sz = quad::size(&out);
        if (new_sz.y / new_sz.x - 1.).abs() > 0.06 && (size.y / new_sz.x - 1.).abs() < 0.1 {
            sides[2] = (q[2], q[3]);
            out = build(&sides)?;
        }
        if let Some(fine) = &self.fine
            && let Some(h) = fine.hug(&out, crate::colors::Kind::Light, 14.)
        {
            return Some(h);
        }
        Some(std::array::from_fn(|i| {
            pos2(out[i].x + if i == 0 || i == 3 { -2. } else { 2. }, out[i].y + if i < 2 { -2. } else { 2. })
        }))
    }

    /// Snaps the record's oval outline to the edge of the dark vinyl.
    pub fn snap_oval(&self, o: Oval) -> Option<Oval> {
        let score = |o: Oval| -> f32 {
            if o.w <= 20. || o.low.y <= 6. {
                return -1.;
            }
            let mut sum = 0.0f32;
            let e = 1.6 / self.z / o.w;
            for i in 0..96 {
                let t = i as f32 / 48. * std::f32::consts::PI;
                let x = o.w * t.cos() + o.low.x * t.sin();
                let y = o.low.y * t.sin();
                let g = 1.4 / self.z / x.hypot(y).max(1.) + e * 0.3;
                let diff = self.light(pos2(o.c.x + x * (1. + g), o.c.y + y * (1. + g)))
                    - self.light(pos2(o.c.x + x * (1. - g), o.c.y + y * (1. - g)));
                sum += diff.clamp(-0.05, 0.22);
            }
            sum / 96.
        };
        let mut best = o;
        let mut top = score(o);
        const DIRS: [(f32, f32, f32, f32, f32); 9] = [
            (1., 0., 0., 0., 0.), (0., 1., 0., 0., 0.), (0., 0., 1., 0., 0.), (0., 0., 0., 1., 0.), (0., 0., 0., 0., 1.),
            (1., 0., 1., 0., 0.), (1., 0., -1., 0., 0.), (0., 1., 0., 0., 1.), (0., 1., 0., 0., -1.),
        ];
        for scale in [0.09f32, 0.05] {
            let mut step = o.w * scale;
            while step > 0.25 {
                let mut better = false;
                let f = o.low.y / o.w;
                for &(x, y, w, u, v) in &DIRS {
                    for d in [-step, step] {
                        let cand = Oval {
                            c: pos2(best.c.x + x * d, best.c.y + y * d * f),
                            w: best.w + w * d,
                            low: vec2(best.low.x + u * d, best.low.y + v * d * f),
                        };
                        let s = score(cand);
                        if s > top + 1e-5 {
                            best = cand;
                            top = s;
                            better = true;
                        }
                    }
                }
                if !better {
                    step /= 1.6;
                }
            }
        }
        (top > 0.02 && (best.w - o.w).abs() < o.w * 0.3 && (best.c - o.c).length() < o.w * 0.3).then_some(best)
    }

    /// Finds the center pin perspective `k` from the bright label edge.
    pub fn pin(&self, o: Oval) -> Option<f32> {
        let mut best: Option<(f32, f32)> = None;
        for i in 0..=30 {
            let k = i as f32 / 100.;
            let d = Disc::from_oval(o, Some(k), vec2(1., 1.), false);
            let ring = |r: f32| -> [f32; 40] {
                std::array::from_fn(|j| {
                    let t = j as f32 / 20. * std::f32::consts::PI;
                    self.light(d.at(r * t.cos(), r * t.sin(), 0.))
                })
            };
            let mut r = 0.27f32;
            while r <= 0.4001 {
                let a = ring(r - 0.025);
                let b = ring(r + 0.025);
                let s: f32 = a.iter().zip(b.iter()).map(|(x, y)| (x - y).min(0.3)).sum::<f32>() / 40.;
                if s > best.map_or(0.08, |b| b.0) {
                    best = Some((s, k));
                }
                r += 0.01;
            }
        }
        best.map(|b| b.1)
    }
}

/// Port of `Trial.fit()` (`--theme-fit`): knocks pieces off and checks that snapping brings them back.
pub fn check_fit() -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let mut bad = false;
    for photo in [crate::scenes::Photo::Morning, crate::scenes::Photo::Night, crate::scenes::Photo::Rain] {
        let pname = match photo {
            crate::scenes::Photo::Morning => "morning",
            crate::scenes::Photo::Night => "night",
            _ => "rain",
        };
        for (cname, cam, bytes) in [
            ("wide", &*WIDE, photo.room().wide.0),
            ("tall", &*TALL, photo.room().tall.0),
        ] {
            let good = Layout::from_camera(cam, "x.webp");
            let img = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)
                .map_err(|e| e.to_string())?
                .into_rgba8();
            let s = Sense::new(&img, &good).ok_or("Sense::new failed")?;
            let off_x = [22., -18., 25., -12.];
            let off_y = [-20., 24., 15., -22.];
            let q: [Pos2; 4] = std::array::from_fn(|i| pos2(good.sleeve[i].x + off_x[i], good.sleeve[i].y + off_y[i]));
            let back = s.snap_quad(&q);
            let o = good.disc.oval();
            let perturbed = Oval { c: pos2(o.c.x + 14., o.c.y - 9.), w: o.w * 1.05, low: vec2(o.low.x + 8., o.low.y * 0.92) };
            let r = s.snap_oval(perturbed);
            let d = r.map(|ov| Disc::from_oval(ov, s.pin(ov), good.size(), false));
            let e1 = back.map_or(999., |b| b.iter().zip(good.sleeve.iter()).map(|(u, v)| (*u - *v).length()).fold(0., f32::max));
            let e2 = r.map_or(999., |ov| {
                (ov.left() - o.left())
                    .length()
                    .max((ov.right() - o.right()).length())
                    .max((ov.top() - o.top()).length())
                    .max((ov.bottom() - o.bottom()).length())
            });
            let e3 = d.map_or(999., |dc| (pos2(dc.cx, dc.cy) - pos2(good.disc.cx, good.disc.cy)).length());
            let exact = Disc::from_oval(o, Some(good.disc.k), good.size(), false);
            lines.push(format!(
                "{pname} {cname}: cover off by {e1:.1} px, record {e2:.1} px, pin {e3:.1} px (k {:.3}, measured {:.3}); round trip a {:.4} b {:.4}; rise {:.0}, measured {:.0}; vinyl {} paper {}",
                d.map_or(-1., |x| x.k), good.disc.k, exact.a - good.disc.a, exact.b - good.disc.b, exact.e, good.disc.e,
                s.vinyl(&good.disc), s.paper(&good.sleeve)
            ));
            if e1 > 20. || e2 > 32. || e3 > 4. {
                bad = true;
            }
        }
    }
    if bad {
        Err(lines.join("\n"))
    } else {
        Ok(lines)
    }
}
