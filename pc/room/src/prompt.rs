//! Ready-made prompts and layout guide PNG for generating a theme photo in any AI image tool.
//! Port of `mac/Prompt.swift`.
use std::collections::HashSet;

use egui::{Color32, Pos2, Rect, pos2, vec2};

use crate::{
    camera::{TALL, WIDE},
    pack::quad,
    paint::{coverage, hex, pack, solid},
};

/// The pieces the app understands in a photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Light,
    Record,
    Arm,
    Cover,
    Shelf,
    Lyrics,
    Front,
}

impl Part {
    pub const ALL: [Part; 7] = [
        Part::Light,
        Part::Record,
        Part::Arm,
        Part::Cover,
        Part::Shelf,
        Part::Lyrics,
        Part::Front,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Part::Light => "light",
            Part::Record => "record",
            Part::Arm => "arm",
            Part::Cover => "cover",
            Part::Shelf => "shelf",
            Part::Lyrics => "lyrics",
            Part::Front => "front",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            Part::Light => "Luz",
            Part::Record => "Disco",
            Part::Arm => "Braço",
            Part::Cover => "Capa",
            Part::Shelf => "Prateleira",
            Part::Lyrics => "Letra",
            Part::Front => "Na frente",
        }
    }

    pub fn color_hex(self) -> u32 {
        match self {
            Part::Light => 0xffb340,
            Part::Record => 0xff5d5d,
            Part::Arm => 0xc9c2b8,
            Part::Cover => 0x5ac8fa,
            Part::Shelf => 0x7ee081,
            Part::Lyrics => 0xd59bff,
            Part::Front => 0xff8ac4,
        }
    }

    pub fn color(self) -> Color32 {
        let c = self.color_hex();
        Color32::from_rgb((c >> 16 & 255) as u8, (c >> 8 & 255) as u8, (c & 255) as u8)
    }

    pub fn needed(self) -> bool {
        matches!(self, Part::Record | Part::Cover)
    }

    pub fn help(self) -> &'static str {
        match self {
            Part::Light => "Arraste até a lâmpada.",
            Part::Record => "Encaixe na borda do vinil.",
            Part::Arm => "Arraste até a base. O braço é do app.",
            Part::Cover => "Um canto em cada ponta.",
            Part::Shelf => "Arraste todas. Com Shift, uma só.",
            Part::Lyrics => "Fica melhor numa parede lisa.",
            Part::Front => "Contorne o que passa na frente do disco ou da capa.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Order {
    pub idea: String,
    pub tall: bool,
    pub count: usize,
    pub parts: HashSet<Part>,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            idea: String::new(),
            tall: false,
            count: 4,
            parts: Part::ALL.into_iter().collect(),
        }
    }
}

impl Order {
    /// Generates the AI prompt (in English, where image models perform best, with the user's idea as written).
    pub fn text(&self) -> String {
        let idea = self.idea.trim();
        let idea = if idea.is_empty() { "a cozy listening corner at night" } else { idea };
        let mut out = vec![
            format!("{} photograph of a real place, in the style and mood of this idea: {idea}.", if self.tall { "Vertical 9:16" } else { "Landscape 16:9" }),
            "The attached image is a layout guide. Keep the position, size and perspective of its shapes exactly. Turn the grey shapes into real objects with real materials and light: dark box = record player, grey strip = shelf, orange circle = light source.".to_string(),
            "COLOR MARKERS, very important: the magenta, green and blue shapes stay in those exact flat colors, like chroma key props placed in a real room. Album cards are solid pure magenta #FF00FF from edge to edge, sides included. The record is one solid pure green #00FF00 disc, with no label and no grooves. The small post is solid pure blue #0000FF. Matte, evenly lit, sharp clean edges, no pattern, no reflections on them and no colored glow around them. Nothing else in the picture is magenta, pure green or pure blue.".to_string(),
            "Camera: straight at the back wall, level horizon, looking slightly down at the surface in front, normal lens, everything in focus.".to_string(),
        ];
        for p in [Part::Record, Part::Arm, Part::Cover, Part::Shelf, Part::Light, Part::Lyrics, Part::Front] {
            if self.parts.contains(&p) || p.needed() {
                if p == Part::Shelf && self.count == 0 {
                    continue;
                }
                out.push(Self::say(p, self.tall, self.count));
            }
        }
        out.push("No people, no text, no letters, no logos, no brands, no watermark, no border.".to_string());
        out.join("\n\n")
    }

    pub fn say(p: Part, tall: bool, count: usize) -> String {
        const NUMBERS: [&str; 9] = ["", "one", "two", "three", "four", "five", "six", "seven", "eight"];
        match p {
            Part::Record => format!(
                "RECORD: a record player {}, on a table or any surface that suits the place. The flat green disc lies on it, seen as a wide ellipse. The whole disc is visible and nothing covers or touches it. The record player has NO tonearm, no needle and no arm of any kind.",
                if tall { "in the lower third, left of center" } else { "in the lower left half" }
            ),
            Part::Arm => "TONEARM BASE: only a short round blue post stands on the record player, behind the disc to the right. Nothing is attached to it.".to_string(),
            Part::Cover => format!(
                "ALBUM COVER: one large magenta square card, twice as tall as the shelf cards, stands upright {}, facing the camera with straight edges. Nothing in front of it.",
                if tall { "behind the record player, to the right" } else { "to the right of the record player" }
            ),
            Part::Shelf => {
                let n = count.clamp(1, 8);
                let phrase = if n == 1 {
                    "one smaller magenta square card stands".to_string()
                } else {
                    format!("{} identical smaller magenta square cards stand in a row", NUMBERS[n])
                };
                format!("SHELF: above, {phrase} on a narrow shelf or ledge, with a gap between them, facing the camera with straight edges.")
            }
            Part::Light => "LIGHT: one clear light source on the left side, visible in the picture, giving soft light to the scene. The cards stay well lit, not in deep shadow.".to_string(),
            Part::Lyrics => format!(
                "EMPTY SPACE: keep the area {} calm and free of objects, with a plain surface behind it. It will hold text later, so leave it empty now.",
                if tall { "between the shelf and the large card" } else { "in the middle, between the shelf and the record player," }
            ),
            Part::Front => "DETAILS: a few objects that tell the story of the place may sit near the bottom corners and edges. They never cover the disc, the post or the cards.".to_string(),
        }
    }

    /// Prompt to fix an existing photo in an AI image editor.
    pub fn fix(p: Part) -> String {
        let keep = "Edit this picture. Change only what I describe and keep everything else identical: same camera, same framing, same light, same objects. ";
        let tail = match p {
            Part::Record => "Paint the whole vinyl record as one solid flat pure green #00FF00 disc, label included, lying flat in the same position and perspective. Remove any tonearm that covers it.",
            Part::Arm => "Remove the tonearm of the record player completely, with its needle and counterweight, and show the record and the surface that were behind it. Keep only a short round post where the arm was attached, painted solid pure blue #0000FF.",
            Part::Cover => "Paint the large album cover solid flat pure magenta #FF00FF from edge to edge, same size, position and perspective.",
            Part::Shelf => "Paint every small album cover on the shelf solid flat pure magenta #FF00FF from edge to edge, same size and position, with a gap between them.",
            Part::Light => "Add one soft, visible light source on the left side that fits the place, and let it light the scene gently.",
            Part::Lyrics => "Remove the objects and decoration from the middle of the back wall, leaving a calm plain surface.",
            Part::Front => "Move any object that covers the record or the album cards to the bottom corners.",
        };
        format!("{keep}{tail}")
    }
}

/// The shelf's places for any count: the row stays in the same space, and covers shrink if needed.
pub fn guide_row(was: &[[Pos2; 4]], n: usize) -> Vec<[Pos2; 4]> {
    if n == 0 {
        return Vec::new();
    }
    if n == was.len() || was.is_empty() {
        return was.to_vec();
    }
    let a = was.first().unwrap();
    let b = was.last().unwrap();
    let x0 = a[0].x;
    let x1 = b[1].x;
    let y = a[3].y;
    let full = a[3].y - a[0].y;
    let nf = n as f32;
    let w = (full * 1.07).min((x1 - x0) / (nf + (nf - 1.) * 0.13));
    let h = w / 1.07;
    let step = if n == 1 { 0. } else { (w * 1.13).min((x1 - x0 - w) / (nf - 1.)) };
    (0..n)
        .map(|i| quad::of(Rect::from_min_size(pos2(x1 - w - step * (n - 1 - i) as f32, y - h), vec2(w, h))))
        .collect()
}

/// Generates the color-coded layout guide image (port of `Guide.image` in `Prompt.swift`).
pub fn guide_image(tall: bool, count: usize) -> image::RgbaImage {
    let c = if tall { &*TALL } else { &*WIDE };
    let (w, h) = (c.size.x as usize, c.size.y as usize);
    let mut px = vec![pack(solid(hex(0x9a9a9a), 1.)); w * h];

    let fill_poly = |px: &mut [Color32], pts: &[Pos2], color: u32| {
        let b = quad::bbox(pts);
        let x0 = (b.min.x.floor() as isize).clamp(0, w as isize) as usize;
        let y0 = (b.min.y.floor() as isize).clamp(0, h as isize) as usize;
        let x1 = (b.max.x.ceil() as isize).clamp(0, w as isize) as usize;
        let y1 = (b.max.y.ceil() as isize).clamp(0, h as isize) as usize;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (bw, bh) = (x1 - x0, y1 - y0);
        let local: Vec<Pos2> = pts.iter().map(|p| pos2(p.x - x0 as f32, p.y - y0 as f32)).collect();
        let cov = coverage(&local, bw, bh);
        let col = hex(color);
        for ly in 0..bh {
            for lx in 0..bw {
                let a = cov[ly * bw + lx];
                if a >= 0.5 {
                    px[(y0 + ly) * w + (x0 + lx)] = Color32::from_rgb(
                        (col[0] * 255. + 0.5) as u8,
                        (col[1] * 255. + 0.5) as u8,
                        (col[2] * 255. + 0.5) as u8,
                    );
                }
            }
        }
    };

    let fill_rect = |px: &mut [Color32], r: Rect, color: u32| {
        fill_poly(px, &quad::of(r), color);
    };

    let ring = |r: f32, height: f32| -> Vec<Pos2> {
        (0..120)
            .map(|i| {
                let t = i as f32 / 60. * std::f32::consts::PI;
                c.at(r * t.cos(), r * t.sin(), height)
            })
            .collect()
    };

    let floor: f32 = if tall { 1880. } else { 1190. };
    fill_rect(&mut px, Rect::from_min_size(pos2(0., floor), vec2(c.size.x, c.size.y - floor)), 0x7c7c7c);

    let shelf = guide_row(&c.shelf, count);
    if let (Some(a), Some(b)) = (shelf.first(), shelf.last()) {
        fill_rect(&mut px, Rect::from_min_size(pos2(a[3].x - 45., a[3].y), vec2(b[2].x - a[3].x + 90., 34.)), 0x5c5c5c);
    }
    for q in &shelf {
        fill_poly(&mut px, q, 0xff00ff);
    }
    fill_poly(&mut px, &c.sleeve, 0xff00ff);

    // Turntable box in perspective
    let top = [c.at(-1.12, -1.1, -0.1), c.at(1.5, -1.1, -0.1), c.at(1.5, 1.25, -0.1), c.at(-1.12, 1.25, -0.1)];
    let low = [c.at(-1.12, 1.25, -0.42), c.at(1.5, 1.25, -0.42)];
    fill_poly(&mut px, &[top[3], top[2], low[1], low[0]], 0x2c2c2c);
    fill_poly(&mut px, &top, 0x404040);
    fill_poly(&mut px, &ring(1., -0.02), 0x202020);
    fill_poly(&mut px, &ring(1., 0.), 0x00ff00);

    // Blue arm base post
    let hl = c.hole;
    fill_rect(&mut px, Rect::from_min_size(pos2(hl.x - c.a * 0.095, hl.y - c.a * 0.14), vec2(c.a * 0.19, c.a * 0.33)), 0x0000ff);

    // Orange light source circle
    let rad = c.size.x * if tall { 0.09 } else { 0.055 };
    let lamp_poly: Vec<Pos2> = (0..72)
        .map(|i| {
            let t = i as f32 / 72. * std::f32::consts::TAU;
            pos2(c.lamp.x + rad * t.cos(), c.lamp.y + rad * t.sin())
        })
        .collect();
    fill_poly(&mut px, &lamp_poly, 0xff9a2e);

    let mut raw = Vec::with_capacity(w * h * 4);
    for col in px {
        raw.extend_from_slice(&col.to_array());
    }
    image::RgbaImage::from_raw(w as u32, h as u32, raw).unwrap()
}
