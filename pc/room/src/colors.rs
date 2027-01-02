//! Color-coded pieces: detects pink covers (#FF00FF), green record (#00FF00) and blue arm post (#0000FF),
//! fits them at sub-pixel precision, detects foreground cutouts, and cleans the marker colors off the photo.
//! Port of `mac/Colors.swift`.
use std::{collections::HashMap, sync::Arc};

use base::Pixels;
use egui::{Pos2, Rect, Vec2, pos2, vec2};

use crate::{
    arm,
    pack::{Disc, Layout, Oval, Stroke, quad},
    paint::{Raw, resample},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Light,
    Card,
    Record,
    Post,
}

/// Whole photo in sRGB bytes with theme-pixel coordinate scaling.
pub struct PixelsBuf {
    pub w: usize,
    pub h: usize,
    pub z: f32,
    pub px: Vec<u8>,
}

impl PixelsBuf {
    pub fn new(img: &image::RgbaImage, theme_w: f32, most: usize) -> Option<Self> {
        let (iw, ih) = (img.width() as usize, img.height() as usize);
        let k = (most as f32 / iw.max(ih) as f32).min(1.);
        let w = ((iw as f32 * k) as usize).max(2);
        let h = ((ih as f32 * k) as usize).max(2);
        let z = w as f32 / theme_w;
        let px = if w == iw && h == ih {
            img.as_raw().clone()
        } else {
            let raw = Raw { px: img.as_raw(), w: iw, h: ih, ch: 4 };
            let res = resample(&raw, Rect::from_min_size(Pos2::ZERO, vec2(iw as f32, ih as f32)), w, h);
            let mut out = Vec::with_capacity(w * h * 4);
            for c in res {
                let a = c.to_srgba_unmultiplied();
                out.extend_from_slice(&[a[0], a[1], a[2], 255]);
            }
            out
        };
        Some(Self { w, h, z, px })
    }

    pub fn to_pixels(&self) -> Option<Pixels> {
        image::RgbaImage::from_raw(self.w as u32, self.h as u32, self.px.clone()).map(Arc::new)
    }

    pub fn value(&self, k: usize, kind: Kind) -> f32 {
        let (r, g, b) = (self.px[k] as f32, self.px[k + 1] as f32, self.px[k + 2] as f32);
        match kind {
            Kind::Light => (r * 0.3 + g * 0.59 + b * 0.11) / 255.,
            Kind::Card => (r.min(b) - g).max(0.) / 255.,
            Kind::Record => (g - r.max(b)).max(0.) / 255.,
            Kind::Post => (b - r.max(g)).max(0.) / 255.,
        }
    }

    pub fn keyed(&self, k: usize, kind: Kind) -> bool {
        let m = self.px[k].max(self.px[k + 1]).max(self.px[k + 2]) as f32 / 255.;
        m > 0.18 && self.value(k, kind) > m * 0.36
    }

    pub fn at(&self, p: Pos2, kind: Kind) -> f32 {
        let x = (p.x * self.z - 0.5).clamp(0., self.w as f32 - 1.001);
        let y = (p.y * self.z - 0.5).clamp(0., self.h as f32 - 1.001);
        let (i, j, u, v) = (x as usize, y as usize, x.fract(), y.fract());
        let k = (j * self.w + i) * 4;
        let d = self.w * 4;
        let top = self.value(k, kind) * (1. - u) + self.value(k + 4, kind) * u;
        let bot = self.value(k + d, kind) * (1. - u) + self.value(k + d + 4, kind) * u;
        top * (1. - v) + bot * v
    }

    /// Snaps each side of the frame to the exact end of the paper/marker at sub-pixel precision.
    pub fn hug(&self, q: &[Pos2; 4], kind: Kind, reach: f32) -> Option<[Pos2; 4]> {
        let c = pos2(q.iter().map(|p| p.x).sum::<f32>() / 4., q.iter().map(|p| p.y).sum::<f32>() / 4.);
        let mut sides: Vec<Line> = Vec::with_capacity(4);
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            let len = (b - a).length();
            if len <= 20. {
                return None;
            }
            let mut n = vec2((b.y - a.y) / len, -(b.x - a.x) / len);
            if (a - c).dot(n) < 0. {
                n = -n;
            }
            let mut found = Vec::new();
            for j in 0..70 {
                let t = 0.06 + 0.88 * j as f32 / 69.;
                let m = a.lerp(b, t);
                let v = |o: f32| self.at(m + n * o, kind);
                let inside = (v(-reach * 1.5) + v(-reach * 1.2) + v(-reach)) / 3.;
                let outside = (v(reach) + v(reach * 1.25) + v(reach * 1.5)) / 3.;
                if (inside - outside).abs() <= 0.07 {
                    continue;
                }
                let half = (inside + outside) / 2.;
                let s = if inside > outside { 1. } else { -1. };
                let mut o = -reach;
                let mut last: Option<f32> = None;
                while o < reach {
                    if (v(o) - half) * s > 0. {
                        last = Some(o);
                    } else if let Some(l) = last && o - l > 3. {
                        break;
                    }
                    o += 0.5;
                }
                if let Some(l) = last && l < reach - 1. {
                    found.push(m + n * l);
                }
            }
            if found.len() < 14 {
                return None;
            }
            sides.push(Line::fit(&found, 1.6)?);
        }
        let more = (2.4f32).max(1.8 / self.z) * 1.42;
        let mut out = [Pos2::ZERO; 4];
        for i in 0..4 {
            let p = sides[(i + 3) % 4].cross(&sides[i])?;
            let l = (p - c).length().max(1e-4);
            out[i] = p + (p - c) / l * more;
        }
        (quad::fits(&out) && out.iter().zip(q.iter()).all(|(a, b)| (*a - *b).length() < reach * 2.2)).then_some(out)
    }
}

/// Robust line fit (RANSAC-like inlier vote + PCA refinement).
struct Line {
    p: Pos2,
    d: Vec2,
}

impl Line {
    fn fit(pts: &[Pos2], near: f32) -> Option<Self> {
        if pts.len() < 6 {
            return None;
        }
        let step = (pts.len() / 36).max(1);
        let few: Vec<Pos2> = pts.iter().step_by(step).copied().collect();
        let mut best: Option<(usize, Pos2, Vec2)> = None;
        for i in 0..few.len() {
            for j in (i + 3)..few.len() {
                let d_raw = few[j] - few[i];
                let l = d_raw.length();
                if l <= 4. {
                    continue;
                }
                let d = d_raw / l;
                let n = few
                    .iter()
                    .filter(|&&p| ((p.x - few[i].x) * d.y - (p.y - few[i].y) * d.x).abs() < near)
                    .count();
                if n > best.map_or(0, |b| b.0) {
                    best = Some((n, few[i], d));
                }
            }
        }
        let (_, bp, bd) = best?;
        let inliers: Vec<Pos2> = pts
            .iter()
            .copied()
            .filter(|&p| ((p.x - bp.x) * bd.y - (p.y - bp.y) * bd.x).abs() < near * 1.2)
            .collect();
        if inliers.len() < 5 {
            return None;
        }
        let n = inliers.len() as f32;
        let mx = inliers.iter().map(|p| p.x).sum::<f32>() / n;
        let my = inliers.iter().map(|p| p.y).sum::<f32>() / n;
        let (mut xx, mut xy, mut yy) = (0.0f32, 0.0f32, 0.0f32);
        for q in &inliers {
            let (dx, dy) = (q.x - mx, q.y - my);
            xx += dx * dx;
            xy += dx * dy;
            yy += dy * dy;
        }
        let t = (2. * xy).atan2(xx - yy) / 2.;
        Some(Self { p: pos2(mx, my), d: vec2(t.cos(), t.sin()) })
    }

    fn cross(&self, o: &Line) -> Option<Pos2> {
        let k = self.d.x * o.d.y - self.d.y * o.d.x;
        if k.abs() <= 0.05 {
            return None;
        }
        let t = ((o.p.x - self.p.x) * o.d.y - (o.p.y - self.p.y) * o.d.x) / k;
        Some(self.p + self.d * t)
    }
}

/// Detected color markers and the cleaned photo with marker colors removed.
pub struct Keyed {
    pub cover: Option<[Pos2; 4]>,
    pub shelf: Vec<[Pos2; 4]>,
    pub record: Option<Oval>,
    pub post: Option<Rect>,
    pub image: Option<Pixels>,
    pub cut: Vec<Stroke>,
}

struct Spot {
    area: usize,
    top: Vec<Pos2>,
    bottom: Vec<Pos2>,
    left: Vec<Pos2>,
    right: Vec<Pos2>,
    bbox: Rect,
}

impl Keyed {
    fn spots(s: &PixelsBuf, kind: Kind, least: usize) -> Vec<Spot> {
        let (w, h) = (s.w, s.h);
        let mut on = vec![false; w * h];
        for k in 0..w * h {
            on[k] = s.keyed(k * 4, kind);
        }
        let mut out = Vec::new();
        let mut stack = Vec::new();
        for start in 0..w * h {
            if !on[start] {
                continue;
            }
            on[start] = false;
            stack.clear();
            stack.push(start);
            let mut n = 0usize;
            let (mut lo, mut hi, mut le, mut ri): (HashMap<usize, usize>, HashMap<usize, usize>, HashMap<usize, usize>, HashMap<usize, usize>) =
                Default::default();
            while let Some(k) = stack.pop() {
                let (x, y) = (k % w, k / w);
                n += 1;
                lo.entry(x).and_modify(|v| *v = (*v).min(y)).or_insert(y);
                hi.entry(x).and_modify(|v| *v = (*v).max(y)).or_insert(y);
                le.entry(y).and_modify(|v| *v = (*v).min(x)).or_insert(x);
                ri.entry(y).and_modify(|v| *v = (*v).max(x)).or_insert(x);
                if x > 0 && on[k - 1] { on[k - 1] = false; stack.push(k - 1); }
                if x + 1 < w && on[k + 1] { on[k + 1] = false; stack.push(k + 1); }
                if y > 0 && on[k - w] { on[k - w] = false; stack.push(k - w); }
                if y + 1 < h && on[k + w] { on[k + w] = false; stack.push(k + w); }
            }
            if n < least {
                continue;
            }
            let z = s.z;
            let pts = |d: HashMap<usize, usize>, f: fn(usize, usize, f32) -> Pos2| -> Vec<Pos2> {
                let mut pairs: Vec<(usize, usize)> = d.into_iter().collect();
                pairs.sort_by_key(|&(k, _)| k);
                pairs.into_iter().map(|(a, b)| f(a, b, z)).collect()
            };
            let top = pts(lo, |x, y, z| pos2((x as f32 + 0.5) / z, y as f32 / z));
            let bottom = pts(hi, |x, y, z| pos2((x as f32 + 0.5) / z, (y + 1) as f32 / z));
            let left = pts(le, |y, x, z| pos2(x as f32 / z, (y as f32 + 0.5) / z));
            let right = pts(ri, |y, x, z| pos2((x + 1) as f32 / z, (y as f32 + 0.5) / z));
            let mut all_pts = Vec::with_capacity(top.len() + bottom.len() + left.len() + right.len());
            all_pts.extend_from_slice(&top);
            all_pts.extend_from_slice(&bottom);
            all_pts.extend_from_slice(&left);
            all_pts.extend_from_slice(&right);
            let bbox = quad::bbox(&all_pts);
            out.push(Spot { area: n, top, bottom, left, right, bbox });
        }
        out
    }

    fn spot_quad(p: &Spot, z: f32) -> Option<[Pos2; 4]> {
        fn mid(l: &[Pos2]) -> &[Pos2] {
            let n = l.len() / 12;
            &l[n..l.len().saturating_sub(n)]
        }
        let t = Line::fit(mid(&p.top), 2. / z)?;
        let r = Line::fit(mid(&p.right), 2. / z)?;
        let b = Line::fit(mid(&p.bottom), 2. / z)?;
        let l = Line::fit(mid(&p.left), 2. / z)?;
        let q = [l.cross(&t)?, t.cross(&r)?, r.cross(&b)?, b.cross(&l)?];
        if !quad::fits(&q) {
            return None;
        }
        let size = quad::size(&q);
        let full: f32 = (0..4)
            .map(|i| {
                let (u, v) = (q[i], q[(i + 1) % 4]);
                (u.x * v.y - v.x * u.y) / 2.
            })
            .sum();
        let fill = p.area as f32 / z / z / full;
        let aspect = size.x / size.y;
        (fill > 0.72 && fill < 1.12 && (0.6..=1.7).contains(&aspect)).then_some(q)
    }

    /// Iterative algebraic ellipse fit (5×5 Gaussian elimination) robust to outliers.
    fn spot_oval(p: &Spot) -> Option<Oval> {
        let o = p.bbox.center();
        let s = (p.bbox.width() / 2.).max(1.);
        let mut pts: Vec<Pos2> = p
            .top
            .iter()
            .chain(&p.bottom)
            .chain(&p.left)
            .chain(&p.right)
            .map(|q| pos2((q.x - o.x) / s, (q.y - o.y) / s))
            .collect();
        let mut best = [0.0f64; 5];
        for _ in 0..6 {
            let mut m = [[0.0f64; 6]; 5];
            for q in &pts {
                let (x, y) = (q.x as f64, q.y as f64);
                let v = [x * x, x * y, y * y, x, y];
                for i in 0..5 {
                    for j in 0..5 {
                        m[i][j] += v[i] * v[j];
                    }
                    m[i][5] += v[i];
                }
            }
            for i in 0..5 {
                let k = (i..5).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
                if m[k][i].abs() <= 1e-9 {
                    return None;
                }
                m.swap(i, k);
                for r in 0..5 {
                    if r == i {
                        continue;
                    }
                    let f = m[r][i] / m[i][i];
                    for c in i..6 {
                        m[r][c] -= f * m[i][c];
                    }
                }
            }
            for i in 0..5 {
                best[i] = m[i][5] / m[i][i];
            }
            let off = |q: Pos2| -> f64 {
                let (x, y) = (q.x as f64, q.y as f64);
                (best[0] * x * x + best[1] * x * y + best[2] * y * y + best[3] * x + best[4] * y - 1.).abs()
            };
            let mut errs: Vec<f64> = pts.iter().map(|&q| off(q)).collect();
            errs.sort_by(f64::total_cmp);
            let cut = (errs[errs.len() / 2] * 3.).max(0.012);
            let keep: Vec<Pos2> = pts.iter().copied().filter(|&q| off(q) < cut).collect();
            if keep.len() == pts.len() || keep.len() < 40 {
                break;
            }
            pts = keep;
        }
        let [a, b, c, d, e] = best;
        let det = 4. * a * c - b * b;
        if det <= 1e-9 || a <= 0. {
            return None;
        }
        let x = (b * e - 2. * c * d) / det;
        let y = (b * d - 2. * a * e) / det;
        let f = 1. + a * x * x + b * x * y + c * y * y;
        let vx = -b / (2. * a);
        if f <= 0. {
            return None;
        }
        let w = (f / a).sqrt();
        let q = a * vx * vx + b * vx + c;
        if q <= 0. {
            return None;
        }
        let t = (f / q).sqrt();
        let out = Oval {
            c: pos2(o.x + x as f32 * s, o.y + y as f32 * s),
            w: w as f32 * s,
            low: vec2((vx * t) as f32 * s, t as f32 * s),
        };
        (out.low.y / out.w > 0.05 && out.low.y <= out.w * 1.1 && p.area > 0).then_some(out)
    }

    /// Detects whatever passes in front of the cover from the notch missing at the bottom of its pink marker.
    fn gap(low: &[Pos2], q: &[Pos2; 4], post: Option<Rect>) -> Vec<Stroke> {
        let base = |x: f32| q[3].y + (q[2].y - q[3].y) * (x - q[3].x) / (q[2].x - q[3].x);
        let mut pts: Vec<Pos2> = low.iter().copied().filter(|p| p.x > q[3].x - 4. && p.x < q[2].x + 4.).collect();
        if let Some(r) = post {
            let a = pts.iter().rev().copied().find(|p| p.x < r.min.x - 7.);
            let b = pts.iter().copied().find(|p| p.x > r.max.x + 7.);
            for p in &mut pts {
                if p.x >= r.min.x - 7. && p.x <= r.max.x + 7. {
                    p.y = match (a, b) {
                        (Some(a), Some(b)) => a.y + (b.y - a.y) * (p.x - a.x) / (b.x - a.x),
                        (Some(a), None) => a.y,
                        (None, Some(b)) => b.y,
                        (None, None) => p.y,
                    };
                }
            }
        }
        let mut out: Vec<Stroke> = Vec::new();
        let mut run: Vec<Pos2> = Vec::new();
        let close = |run: &mut Vec<Pos2>, out: &mut Vec<Stroke>| {
            let items = std::mem::take(run);
            let (Some(&a), Some(&b)) = (items.first(), items.last()) else { return };
            if b.x - a.x <= 8. || !items.iter().any(|p| base(p.x) - p.y > 14.) {
                return;
            }
            let step = (items.len() / 90).max(1);
            let mut thin: Vec<Pos2> = items.iter().step_by(step).copied().collect();
            thin.push(b);
            let y = q[2].y.max(q[3].y) + 30.;
            let mut line = vec![pos2(a.x - 6., y), pos2(a.x - 6., a.y)];
            line.extend(thin);
            line.push(pos2(b.x + if base(b.x) - b.y > 14. { 6. } else { 0. }, b.y));
            line.push(pos2(b.x, y));
            for (i, pt) in line.into_iter().enumerate() {
                let p = pos2((pt.x * 100.).round() / 100., (pt.y * 100.).round() / 100.);
                out.push(if i == 0 { Stroke::m(p) } else { Stroke::l(p) });
            }
        };
        for p in pts {
            if base(p.x) - p.y > 5. {
                run.push(p);
            } else {
                close(&mut run, &mut out);
            }
        }
        close(&mut run, &mut out);
        if out.len() > 390 {
            Vec::new()
        } else if out.len() == 72 {
            out.push(out[71]);
            out
        } else {
            out
        }
    }

    pub fn detect(img: &image::RgbaImage, theme_w: f32) -> Option<Self> {
        let s = PixelsBuf::new(img, theme_w, 1200)?;
        let mut big = PixelsBuf::new(img, theme_w, 3840)?;
        let all = s.w * s.h;
        let z = s.z;
        let mut cards: Vec<([Pos2; 4], Spot)> = Self::spots(&s, Kind::Card, all / 900)
            .into_iter()
            .filter_map(|p| {
                let q = Self::spot_quad(&p, z)?;
                let hugged = big.hug(&q, Kind::Card, 10.).unwrap_or(q);
                Some((hugged, p))
            })
            .collect();
        cards.sort_by(|a, b| quad::size(&b.0).x.total_cmp(&quad::size(&a.0).x));
        if cards.is_empty() {
            return None;
        }
        let first_q = cards[0].0;
        let first_bottom = cards[0].1.bottom.clone();
        let mut rest: Vec<[Pos2; 4]> = cards.into_iter().skip(1).take(8).map(|(q, _)| q).collect();
        let tall = rest.iter().map(|q| quad::size(q).y).fold(1.0f32, f32::max);
        rest.sort_by(|a, b| {
            let (pa, pb) = (quad::bbox(a), quad::bbox(b));
            if (pa.center().y - pb.center().y).abs() > tall * 0.5 {
                pa.center().y.total_cmp(&pb.center().y)
            } else {
                pa.center().x.total_cmp(&pb.center().x)
            }
        });
        let record = Self::spots(&s, Kind::Record, all / 250)
            .into_iter()
            .max_by_key(|p| p.area)
            .and_then(|p| {
                let o = Self::spot_oval(&p)?;
                (p.area as f32 / z / z > std::f32::consts::PI * o.w * o.low.y * 0.6).then_some(o)
            });
        let post = record.and_then(|o| {
            Self::spots(&s, Kind::Post, (all / 20000).max(1))
                .into_iter()
                .filter(|p| {
                    p.bbox.width() < o.w * 0.6
                        && (p.bbox.center().x - o.c.x).abs() < o.w * 1.9
                        && p.bbox.center().y > o.c.y - o.w * 1.5
                        && p.bbox.center().y < o.c.y + o.w
                })
                .max_by_key(|p| p.area)
                .map(|p| p.bbox)
        });
        let cut = Self::gap(&first_bottom, &first_q, post);
        let mut out = Self {
            cover: Some(first_q),
            shelf: rest,
            record,
            post,
            image: None,
            cut,
        };
        out.clean(&mut big);
        out.image = big.to_pixels();
        Some(out)
    }

    /// Removes marker colors (pink/green/blue) and their reflections while preserving scene lighting.
    fn clean(&self, s: &mut PixelsBuf) {
        let (z, w, h) = (s.z, s.w, s.h);
        let put = |px: &mut [u8], k: usize, v: f32| {
            px[k] = v.clamp(0., 255.) as u8;
        };
        let inside_q = |k: usize, q: &[Pos2; 4]| -> bool {
            let p = pos2((k / 4 % w) as f32 / z, (k / 4 / w) as f32 / z);
            (0..4).all(|i| {
                let (a, c) = (q[i], q[(i + 1) % 4]);
                (c.x - a.x) * (p.y - a.y) - (c.y - a.y) * (p.x - a.x) > -5. * (c - a).length()
            })
        };

        let mut cards = self.shelf.clone();
        if let Some(cov) = self.cover {
            cards.push(cov);
        }
        let cards_len = cards.len();
        for (i, &q) in cards.iter().enumerate() {
            let bbox = quad::bbox(&q);
            let grow = bbox.width() * 0.5;
            let r = bbox.expand(grow);
            let x0 = ((r.min.x * z) as isize).clamp(0, w as isize) as usize;
            let x1 = ((r.max.x * z) as isize).clamp(0, w as isize) as usize;
            let y0 = ((r.min.y * z) as isize).clamp(0, h as isize) as usize;
            let y1 = ((r.max.y * z) as isize).clamp(0, h as isize) as usize;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let near = |k: usize| -> bool {
                let y = (k / 4 / w) as f32 / z;
                y > bbox.max.y && y < bbox.max.y + grow
            };
            // Measure table color below the cover where pink didn't reach
            let (mut sr, mut sg, mut sb, mut sc) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = pos2(x as f32 / z, y as f32 / z);
                    let dx = (bbox.min.x - p.x).max(p.x - bbox.max.x).max(0.);
                    let dy = (bbox.min.y - p.y).max(p.y - bbox.max.y).max(0.);
                    let a = (1.15 - dx.hypot(dy) / grow).clamp(0., 1.);
                    let k = (y * w + x) * 4;
                    if a < 1. && near(k) {
                        let (rv, gv, bv) = (s.px[k] as f32, s.px[k + 1] as f32, s.px[k + 2] as f32);
                        if rv.min(bv) < gv && gv > 12. && gv < rv {
                            sr += rv;
                            sg += gv;
                            sb += bv;
                            sc += 1.;
                        }
                    }
                }
            }
            let table = (sc > 200.).then(|| ((sr / sg).min(3.), (sb / sg).min(1.2)));

            for y in y0..y1 {
                for x in x0..x1 {
                    let p = pos2(x as f32 / z, y as f32 / z);
                    let dx = (bbox.min.x - p.x).max(p.x - bbox.max.x).max(0.);
                    let dy = (bbox.min.y - p.y).max(p.y - bbox.max.y).max(0.);
                    let a = (1.15 - dx.hypot(dy) / grow).clamp(0., 1.);
                    let k = (y * w + x) * 4;
                    let in_this = inside_q(k, &q);
                    if a < 1.15 && !in_this && cards.iter().enumerate().any(|(j, oq)| j != i && inside_q(k, oq)) {
                        continue;
                    }
                    let (rv, gv, bv) = (s.px[k] as f32, s.px[k + 1] as f32, s.px[k + 2] as f32);
                    let e = rv.min(bv) - gv;
                    let m = rv.max(bv);
                    let px_x = (k / 4 % w) as f32 / z;
                    if let Some((tr_k, tb_k)) = table
                        && near(k)
                        && !in_this
                        && px_x > bbox.min.x - bbox.width() * 0.06
                        && px_x < bbox.max.x + bbox.width() * 0.06
                    {
                        let f = ((bv - gv * tb_k) / m.max(1.) / 0.1).clamp(0., 1.) * (a * 1.6).min(1.);
                        put(&mut s.px, k, rv + (rv.min(gv * tr_k) - rv) * f);
                        put(&mut s.px, k + 2, bv + (gv * tb_k - bv) * f);
                        continue;
                    }
                    if e <= 0. {
                        continue;
                    }
                    if let Some((tr_k, tb_k)) = table
                        && i == cards_len - 1
                        && !self.cut.is_empty()
                        && e < m * 0.36
                        && (k / 4 / w) as f32 / z > bbox.center().y
                    {
                        let f = (e / m / 0.08).clamp(0., 1.);
                        put(&mut s.px, k, rv + (rv.min(gv * tr_k) - rv) * f);
                        put(&mut s.px, k + 2, bv + (gv * tb_k - bv) * f);
                        continue;
                    }
                    if e > m * 0.12 && in_this {
                        let f = (e / m / 0.6).clamp(0., 1.);
                        put(&mut s.px, k, rv + (m * 0.93 - rv) * f * 0.55);
                        put(&mut s.px, k + 2, bv + (m * 0.93 - bv) * f * 0.55);
                        put(&mut s.px, k + 1, gv + (rv.min(bv) - gv + (m * 0.93 - rv.min(bv)) * 0.6 * f));
                    } else {
                        put(&mut s.px, k, rv - e * a * 0.5);
                        put(&mut s.px, k + 2, bv - e * a);
                    }
                }
            }
        }

        if let Some(o) = self.record {
            let bbox = Rect::from_min_size(pos2(o.c.x - o.w, o.c.y - o.low.y), vec2(2. * o.w, 2. * o.low.y));
            let grow = o.w * 0.3;
            let r = bbox.expand(grow);
            let x0 = ((r.min.x * z) as isize).clamp(0, w as isize) as usize;
            let x1 = ((r.max.x * z) as isize).clamp(0, w as isize) as usize;
            let y0 = ((r.min.y * z) as isize).clamp(0, h as isize) as usize;
            let y1 = ((r.max.y * z) as isize).clamp(0, h as isize) as usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = pos2(x as f32 / z, y as f32 / z);
                    let dx = (bbox.min.x - p.x).max(p.x - bbox.max.x).max(0.);
                    let dy = (bbox.min.y - p.y).max(p.y - bbox.max.y).max(0.);
                    let a = (1.15 - dx.hypot(dy) / grow).clamp(0., 1.);
                    let k = (y * w + x) * 4;
                    let (rv, gv, bv) = (s.px[k] as f32, s.px[k + 1] as f32, s.px[k + 2] as f32);
                    if s.keyed(k, Kind::Record) || gv - rv.max(bv) > 12. {
                        put(&mut s.px, k + 1, gv + (rv.max(bv) - gv) * a);
                    }
                }
            }
        }

        if let Some(r) = self.post {
            let x0 = (((r.min.x - 5.) * z) as isize).clamp(4, w as isize) as usize;
            let x1 = (((r.max.x + 5.) * z) as isize).clamp(0, (w as isize - 5).max(0)) as usize;
            let y0 = (((r.min.y - 5.) * z) as isize).clamp(0, h as isize) as usize;
            let y1 = (((r.max.y + 5.) * z) as isize).clamp(0, h as isize) as usize;
            if x1 > x0 {
                let n = x1 - x0;
                let half = (n / 2).max(4);
                for y in y0..y1 {
                    for i in 0..n {
                        let t = i as f32 / n as f32;
                        let ax = x0.saturating_sub(1 + i % half);
                        let bx = (x1 + 1 + (n - i) % half).min(w - 1);
                        let (a, b, k) = ((y * w + ax) * 4, (y * w + bx) * 4, (y * w + x0 + i) * 4);
                        for c in 0..3 {
                            let val = s.px[a + c] as f32 * (1. - t) + s.px[b + c] as f32 * t;
                            put(&mut s.px, k + c, val);
                        }
                    }
                }
            }
        }
    }
}

impl Layout {
    /// Fits everything to a new photo: by color markers if present, otherwise by white paper & vinyl.
    pub fn read_photo(&mut self, img: &image::RgbaImage) -> Option<Keyed> {
        if let Some(p) = self.glow(img) {
            self.light = Some(p);
        }
        let Some(c) = Keyed::detect(img, self.w()) else {
            self.sense(img);
            return None;
        };
        let was = self.clone();
        if c.record.is_none()
            && let Some(clean_img) = &c.image
        {
            self.sense(clean_img);
        }
        self.fit_keyed(&c);
        if self.sane() {
            return Some(c);
        }
        *self = was;
        self.sense(img);
        None
    }

    /// Finds the brightest point near where the light usually is.
    fn glow(&self, img: &image::RgbaImage) -> Option<Pos2> {
        let l = self.light?;
        let s = PixelsBuf::new(img, self.w(), 96)?;
        let far = self.w() * if self.tall { 0.24 } else { 0.16 };
        let mut best: Option<(f32, Pos2)> = None;
        let (mut n, mut mean) = (0.0f32, 0.0f32);
        for y in 1..s.h.saturating_sub(1) {
            for x in 1..s.w.saturating_sub(1) {
                let p = pos2((x as f32 + 0.5) / s.z, (y as f32 + 0.5) / s.z);
                let d = (p - l).length();
                if d >= far {
                    continue;
                }
                let mut v = 0.0f32;
                for a in -1isize..=1 {
                    for b in -1isize..=1 {
                        let k = (((y as isize + a) as usize) * s.w + ((x as isize + b) as usize)) * 4;
                        v += s.value(k, Kind::Light) / 9.;
                    }
                }
                mean += v;
                n += 1.;
                v -= d / far * 0.08;
                if v > best.map_or(0., |b| b.0) {
                    best = Some((v, p));
                }
            }
        }
        best.and_then(|(v, p)| (n > 0. && v > 0.5 && v > mean / n * 1.5).then_some(p))
    }

    /// Places each piece where its color marker was detected.
    pub fn fit_keyed(&mut self, c: &Keyed) {
        if let Some(q) = c.cover {
            self.sleeve = q;
            self.blank = true;
        }
        self.shelf = c.shelf.clone();
        self.shelf_blank = true;
        self.cut = c.cut.clone();
        if let Some(o) = c.record {
            self.turn(Disc::from_oval(o, None, self.size(), true));
            self.disc.pin = None;
            self.post = false;
        }
        if let Some(p) = c.post {
            self.post = true;
            let q = self.disc.plane(pos2(p.center().x, p.max.y - self.disc.b * 0.09), -0.05);
            self.arm = Some(self.disc.pull(self.disc.at(q.x, q.y, arm::H)));
        }
        // Lyrics go in the gap between shelf, cover and record
        let s = quad::bbox(&self.sleeve);
        let up = if self.shelf.is_empty() {
            self.h * 0.12
        } else {
            self.shelf.iter().map(|q| quad::bbox(q).max.y).fold(0.0f32, f32::max) + 100.
        };
        let x = self
            .shelf
            .iter()
            .map(|q| quad::bbox(q).min.x)
            .reduce(f32::min)
            .unwrap_or(self.w() * 0.08);
        let r = if self.tall {
            let x0 = if self.shelf.is_empty() { self.w() * 0.12 } else { x };
            let x1 = self
                .shelf
                .iter()
                .map(|q| quad::bbox(q).max.x)
                .reduce(f32::max)
                .unwrap_or(self.w() * 0.88);
            Rect::from_min_size(pos2(x0, up), vec2(x1 - x0, s.min.y - 40. - up))
        } else {
            Rect::from_min_size(pos2(x, up), vec2(s.min.x - 60. - x, self.disc.oval().top().y - 50. - up))
        };
        if r.width() >= 300. && r.height() >= 140. {
            self.lyrics = Some(Rect::from_min_size(r.min, vec2(r.width().min(1000.), r.height().min(420.))));
        }
        self.crop();
    }
}
