//! The scenes as data: photos, themes and the details the person changes on top. On the Mac it's `Themes.swift`, with the same numbers.
use crate::{bake::Tint, paint::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Photo { Morning, Night, Rain, Golden, Snow, City }

/// What falls or floats in the room. `Leaves` is the shadow on the wall; `Drops`, the water on the camera glass; `Rain`, the one falling outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Air { None, Leaves, Drops, Rain, Snow, Dust }

/// Everything that changes with the photo.
pub struct Room {
    /// Landscape and portrait: photo and mask (red: turntable; green: wood; blue: window glass).
    pub wide: (&'static [u8], &'static [u8]), pub tall: (&'static [u8], &'static [u8]),
    /// `pane`: the photo has a window, and the weather stays outside. `shade` darkens label and arm.
    pub air: Air, pub day: bool, pub pane: bool, pub shade: Option<(Rgb, f32)>,
}
macro_rules! img { ($k:literal, $n:literal) => { include_bytes!(concat!("../../../mac/img/", $k, $n, ".webp")) } }
macro_rules! room { ($n:literal, $m:literal, $air:expr, $day:expr, $pane:expr, $shade:expr) => { Room {
    wide: (img!("wide-", $n), img!("mask-wide-", $m)), tall: (img!("tall-", $n), img!("mask-tall-", $m)), air: $air, day: $day, pane: $pane, shade: $shade } } }
static ROOMS: [Room; 6] = [
    room!("morning", "morning", Air::Leaves, true, false, None),
    room!("night", "morning", Air::None, false, false, Some((rgb(30, 14, 4), 0.36))),
    room!("rain", "morning", Air::Drops, false, false, Some((rgb(8, 16, 24), 0.34))),
    room!("golden", "golden", Air::Dust, true, false, Some((rgb(60, 24, 4), 0.14))),
    room!("snow", "snow", Air::Snow, false, true, Some((rgb(12, 14, 22), 0.30))),
    room!("city", "city", Air::None, false, true, Some((rgb(12, 9, 14), 0.36))),
];
impl Photo { pub fn room(self) -> &'static Room { &ROOMS[self as usize] } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme { pub id: &'static str, pub title: &'static str, pub swatch: [u32; 2], pub(crate) photo: Photo, pub(crate) tint: Tint }
const fn theme(id: &'static str, title: &'static str, photo: Photo, tint: Tint, swatch: [u32; 2]) -> Theme { Theme { id, title, swatch, photo, tint } }
const fn bath(room: u32, light: u32, strength: f32) -> Tint { Tint::Fixed(Palette::new(room, light, strength)) }
/// The automatic theme follows the hour: morning, golden late afternoon, night.
pub(crate) fn now(hour: u32) -> &'static str { match hour { 6..16 => "manha", 16..18 => "dourada", _ => "noite" } }
/// "auto" follows the hour; "capa" takes the album's color.
pub const THEMES: &[Theme] = &[
    theme("auto", "Automático", Photo::Night, Tint::None, [0xf3dfb8, 0x4a2c1a]),
    theme("capa", "Do álbum", Photo::Night, Tint::Album, [0xd8d4cc, 0x55555c]),
    theme("manha", "Manhã", Photo::Morning, Tint::None, [0xfff3da, 0xd9b98a]),
    theme("noite", "Noite", Photo::Night, Tint::None, [0xffb060, 0x3a2015]),
    theme("chuva", "Chuva", Photo::Rain, Tint::None, [0x9fb6c4, 0x263640]),
    theme("dourada", "Hora dourada", Photo::Golden, Tint::None, [0xffc98a, 0xb9693c]),
    theme("neve", "Neve", Photo::Snow, Tint::None, [0xe6eef6, 0x5f7690]),
    theme("cidade", "Cidade", Photo::City, Tint::None, [0xf0b56a, 0x141a2c]),
    theme("entardecer", "Entardecer", Photo::Night, bath(0xb0486e, 0xff9a4d, 0.62), [0xff9a4d, 0xb0486e]),
    theme("neon", "Neon", Photo::Rain, bath(0x5a3fd6, 0xff4fc0, 0.8), [0xff4fc0, 0x5a3fd6]),
    theme("floresta", "Floresta", Photo::Night, bath(0x3f7a52, 0xffc070, 0.62), [0xffc070, 0x3f7a52]),
];
pub(crate) fn look(id: &str) -> (Photo, Tint) { THEMES.iter().find(|t| t.id == id).map_or((Photo::Night, Tint::None), |t| (t.photo, t.tint)) }

/// Finish: how much of the original color leaves and by how much the rest is multiplied.
#[derive(Debug, PartialEq)]
pub struct Finish { pub id: &'static str, pub title: &'static str, pub swatch: u32, pub(crate) gray: f32, pub(crate) tint: Rgb }
/// New paint over the turntable's wine red, whose mean brightness is `base`.
const fn paint(id: &'static str, title: &'static str, c: u32, base: f32, swatch: u32) -> Finish { let c = hex(c); Finish { id, title, swatch, gray: 1., tint: [c[0] / base, c[1] / base, c[2] / base] } }
pub static DECKS: [Finish; 4] = [Finish { id: "", title: "Vinho", swatch: 0x7a2320, gray: 0., tint: [1.; 3] }, paint("verde", "Verde", 0x33473c, 0.21, 0x3f6b57), paint("azul", "Azul", 0x2f3b50, 0.21, 0x40598a), paint("preto", "Preto", 0x1d1b1b, 0.19, 0x1d1b1b)];
pub static WOODS: [Finish; 4] = [Finish { id: "", title: "Carvalho", swatch: 0xb98a5c, gray: 0., tint: [1.; 3] }, Finish { id: "clara", title: "Freixo", swatch: 0xd6c8b4, gray: 0.5, tint: [1.08, 1.10, 1.16] },
    Finish { id: "nogueira", title: "Nogueira", swatch: 0x6b452c, gray: 0.22, tint: [0.57, 0.47, 0.40] }, Finish { id: "ebano", title: "Ébano", swatch: 0x2c2827, gray: 0.55, tint: [0.27, 0.26, 0.27] }];
/// Weather: stored code and name on screen.
pub const AIRS: [(&str, &str); 5] = [("auto", "Do tema"), ("nada", "Nada"), ("chuva", "Chuva"), ("neve", "Neve"), ("poeira", "Poeira")];

/// Details that apply to any theme. The default is the photo as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decor { pub deck: &'static str, pub wood: &'static str, pub air: &'static str, pub bright: i32, pub warm: i32 }
impl Default for Decor { fn default() -> Self { Self { deck: "", wood: "", air: "auto", bright: 0, warm: 0 } } }
impl Decor {
    pub const KEYS: [&'static str; 5] = ["toca", "madeira", "clima", "luz_abajur", "tom_abajur"];
    pub fn get(&self, key: &str) -> String { match key { "toca" => self.deck.into(), "madeira" => self.wood.into(), "clima" => self.air.into(), "luz_abajur" => self.bright.to_string(), _ => self.warm.to_string() } }
    /// An unknown value becomes the default.
    pub fn set(&mut self, key: &str, v: &str) {
        let pick = |all: &'static [Finish]| all.iter().find(|f| f.id == v).map_or("", |f| f.id); let n = v.parse().unwrap_or(0).clamp(-100, 100);
        match key { "toca" => self.deck = pick(&DECKS), "madeira" => self.wood = pick(&WOODS), "clima" => self.air = AIRS.iter().find(|a| a.0 == v).map_or("auto", |a| a.0), "luz_abajur" => self.bright = n, "tom_abajur" => self.warm = n, _ => {} }
    }
    /// What changes in the photo. The weather goes on top of it.
    pub(crate) fn paint(self) -> Self { Self { air: "auto", ..self } }
    pub(crate) fn plain(self) -> bool { self.paint() == Self::default() }
    #[cfg(test)]
    pub(crate) fn sky(self, photo: Photo) -> Air { let r = photo.room(); match self.air { "nada" => Air::None, "chuva" => if r.pane { Air::Rain } else { Air::Drops }, "neve" => Air::Snow, "poeira" => Air::Dust, _ => r.air } }
    pub(crate) fn sky_for(self, default_air: Air, pane: bool) -> Air {
        match self.air { "nada" => Air::None, "chuva" => if pane { Air::Rain } else { Air::Drops }, "neve" => Air::Snow, "poeira" => Air::Dust, _ => default_air }
    }
    /// Snow and rain outside: the room has to be redrawn on top of them.
    #[cfg(test)]
    pub(crate) fn outside(self, photo: Photo) -> bool { photo.room().pane && matches!(self.sky(photo), Air::Rain | Air::Snow) }
    /// Color and strength of the light that breathes around the lamp.
    pub(crate) fn glow(self, base: Rgb) -> (Rgb, f32) {
        let far = if self.warm < 0 { [0.86, 0.92, 1.] } else { [1., 0.48, 0.14] }; let b = self.bright as f32 / 100.;
        (mix(base, far, self.warm.abs() as f32 / 100. * 0.7), 1. + b * if b < 0. { 0.9 } else { 0.7 })
    }
}

fn knee(c: f32) -> f32 { if c < 0.8 { c } else { 0.8 + 0.2 * (1. - ((0.8 - c) / 0.2).exp()) } }
fn finish(c: Rgb, f: &Finish, a: f32) -> Rgb { let l = lum(c); std::array::from_fn(|i| c[i] + (knee((c[i] + (l - c[i]) * f.gray) * f.tint[i]) - c[i]) * a) }
/// Paints a point: `mark` says how much of it is turntable, wood and glass; `far` is the distance from the lamp in photo pixels.
pub(crate) struct Brush { deck: Option<&'static Finish>, wood: Option<&'static Finish>, bright: f32, warm: f32 }
impl Brush {
    pub fn new(d: Decor) -> Self { let of = |id: &str, all: &'static [Finish]| all.iter().find(|f| !id.is_empty() && f.id == id); Self { deck: of(d.deck, &DECKS), wood: of(d.wood, &WOODS), bright: d.bright as f32 / 100., warm: d.warm as f32 / 100. } }
    pub fn lit(&self) -> bool { self.bright != 0. || self.warm != 0. }
    pub fn dab(&self, mut c: Rgb, mark: Rgb, far2: f32) -> Rgb {
        if let Some(f) = self.deck && mark[0] > 0. { c = finish(c, f, mark[0]) }
        if let Some(f) = self.wood && mark[1] > 0. { c = finish(c, f, mark[1]) }
        if self.lit() { // the light falls off with distance and doesn't reach outside the window
            let f = (1. - mark[2]) / (1. + far2 / 384_400.); let t = self.warm.abs() * (f * 1.15).min(1.);
            if self.warm < 0. { let l = lum(c); c = mix(c, [l; 3], 0.5 * t) } // cold light takes the orange away
            let tone = if self.warm > 0. { [0.04, -0.10, -0.38] } else { [-0.10, 0., 0.24] };
            for i in 0..3 {
                c[i] *= 1. + tone[i] * t;
                if self.bright < 0. { c[i] *= 1. + self.bright * 0.62 * f } else if self.bright > 0. { let v = c[i].min(1.); c[i] = 1. - (1. - v) * (1. - v * self.bright * 0.75 * f) }
                c[i] += (knee(c[i]) - c[i]) * (3. * t).min(1.);
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn details_round_trip() {
        let mut d = Decor::default(); for (k, v) in Decor::KEYS.iter().zip(["verde", "ebano", "neve", "-40", "250"]) { d.set(k, v) }
        assert_eq!((d.deck, d.wood, d.air, d.bright, d.warm), ("verde", "ebano", "neve", -40, 100));
        let mut e = Decor::default(); for k in Decor::KEYS { e.set(k, &d.get(k)) } assert_eq!(d, e);
        for k in Decor::KEYS { e.set(k, "???") } assert_eq!(e, Decor::default());
    }
    #[test]
    fn without_changes_the_photo_stays_the_same() { let c = [0.9, 0.5, 0.2]; assert_eq!(Brush::new(Decor::default()).dab(c, [1.; 3], 0.), c); assert!(Decor { air: "neve", ..Default::default() }.plain()) }
    #[test]
    fn lamp_light_goes_the_right_way() {
        let c = [0.6, 0.45, 0.3]; let go = |bright, warm| Brush::new(Decor { bright, warm, ..Default::default() }).dab(c, [0.; 3], 0.);
        assert!(go(-100, 0)[0] < c[0] && go(100, 0)[0] > c[0]); assert!(go(0, 100)[2] < c[2] && go(0, -100)[2] / go(0, -100)[0] > c[2] / c[0]);
        assert_eq!(Brush::new(Decor { bright: -100, ..Default::default() }).dab(c, [0., 0., 1.], 0.), c, "outside does not change");
    }
    #[test]
    fn automatic_follows_the_hour() { assert_eq!([5, 6, 15, 16, 17, 18, 23].map(now), ["noite", "manha", "manha", "dourada", "dourada", "noite", "noite"]); }
    #[test]
    fn weather_depends_on_the_photo() {
        let d = |air| Decor { air, ..Default::default() };
        assert_eq!((d("auto").sky(Photo::Snow), d("chuva").sky(Photo::Night), d("chuva").sky(Photo::City), d("nada").sky(Photo::Rain)), (Air::Snow, Air::Drops, Air::Rain, Air::None));
        assert!(d("neve").outside(Photo::City) && !d("neve").outside(Photo::Night) && !d("poeira").outside(Photo::Snow));
        assert_eq!(look("cidade").0, Photo::City); assert_eq!(look("???").0, Photo::Night);
    }
}
