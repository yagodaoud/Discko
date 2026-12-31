//! As cenas como dados: fotos, temas e os detalhes que a pessoa muda por cima. No Mac é o `Temas.swift`, com os mesmos números.
use crate::{forno::Tint, tinta::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Photo { Manha, Noite, Chuva, Dourada, Neve, Cidade }

/// O que cai ou flutua na sala. `Folhas` é a sombra na parede; `Gotas`, a água no vidro da câmera; `Chuva`, a que cai lá fora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Air { Nada, Folhas, Gotas, Chuva, Neve, Poeira }

/// Tudo o que muda com a foto.
pub struct Room {
    /// Deitada e em pé: foto e máscara (vermelho: toca-discos; verde: madeira; azul: vidro da janela).
    pub wide: (&'static [u8], &'static [u8]), pub tall: (&'static [u8], &'static [u8]),
    /// `pane`: a foto tem janela, e o tempo fica do lado de fora. `shade` escurece selo e braço.
    pub air: Air, pub day: bool, pub pane: bool, pub shade: Option<(Rgb, f32)>,
}
macro_rules! img { ($k:literal, $n:literal) => { include_bytes!(concat!("../../../nativo/img/", $k, $n, ".webp")) } }
macro_rules! room { ($n:literal, $m:literal, $air:expr, $day:expr, $pane:expr, $shade:expr) => { Room {
    wide: (img!("larga-", $n), img!("mascara-larga-", $m)), tall: (img!("alta-", $n), img!("mascara-alta-", $m)), air: $air, day: $day, pane: $pane, shade: $shade } } }
static ROOMS: [Room; 6] = [
    room!("manha", "manha", Air::Folhas, true, false, None),
    room!("noite", "manha", Air::Nada, false, false, Some((rgb(30, 14, 4), 0.36))),
    room!("chuva", "manha", Air::Gotas, false, false, Some((rgb(8, 16, 24), 0.34))),
    room!("dourada", "dourada", Air::Poeira, true, false, Some((rgb(60, 24, 4), 0.14))),
    room!("neve", "neve", Air::Neve, false, true, Some((rgb(12, 14, 22), 0.30))),
    room!("cidade", "cidade", Air::Nada, false, true, Some((rgb(12, 9, 14), 0.36))),
];
impl Photo { pub fn room(self) -> &'static Room { &ROOMS[self as usize] } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme { pub id: &'static str, pub title: &'static str, pub swatch: [u32; 2], pub(crate) photo: Photo, pub(crate) tint: Tint }
const fn theme(id: &'static str, title: &'static str, photo: Photo, tint: Tint, swatch: [u32; 2]) -> Theme { Theme { id, title, swatch, photo, tint } }
const fn bath(room: u32, light: u32, strength: f32) -> Tint { Tint::Fixed(Palette::new(room, light, strength)) }
/// O tema automático segue a hora: manhã, fim de tarde dourado, noite.
pub(crate) fn now(hour: u32) -> &'static str { match hour { 6..16 => "manha", 16..18 => "dourada", _ => "noite" } }
/// "auto" segue a hora; "capa" recebe a cor do álbum.
pub const THEMES: &[Theme] = &[
    theme("auto", "Automático", Photo::Noite, Tint::None, [0xf3dfb8, 0x4a2c1a]),
    theme("capa", "Do álbum", Photo::Noite, Tint::Album, [0xd8d4cc, 0x55555c]),
    theme("manha", "Manhã", Photo::Manha, Tint::None, [0xfff3da, 0xd9b98a]),
    theme("noite", "Noite", Photo::Noite, Tint::None, [0xffb060, 0x3a2015]),
    theme("chuva", "Chuva", Photo::Chuva, Tint::None, [0x9fb6c4, 0x263640]),
    theme("dourada", "Hora dourada", Photo::Dourada, Tint::None, [0xffc98a, 0xb9693c]),
    theme("neve", "Neve", Photo::Neve, Tint::None, [0xe6eef6, 0x5f7690]),
    theme("cidade", "Cidade", Photo::Cidade, Tint::None, [0xf0b56a, 0x141a2c]),
    theme("entardecer", "Entardecer", Photo::Noite, bath(0xb0486e, 0xff9a4d, 0.62), [0xff9a4d, 0xb0486e]),
    theme("neon", "Neon", Photo::Chuva, bath(0x5a3fd6, 0xff4fc0, 0.8), [0xff4fc0, 0x5a3fd6]),
    theme("floresta", "Floresta", Photo::Noite, bath(0x3f7a52, 0xffc070, 0.62), [0xffc070, 0x3f7a52]),
];
pub(crate) fn look(id: &str) -> (Photo, Tint) { THEMES.iter().find(|t| t.id == id).map_or((Photo::Noite, Tint::None), |t| (t.photo, t.tint)) }

/// Acabamento: quanto da cor original sai e por quanto o resto é multiplicado.
#[derive(Debug, PartialEq)]
pub struct Finish { pub id: &'static str, pub title: &'static str, pub swatch: u32, pub(crate) gray: f32, pub(crate) tint: Rgb }
/// Tinta nova sobre o vinho do toca-discos, que tem brilho médio `base`.
const fn paint(id: &'static str, title: &'static str, c: u32, base: f32, swatch: u32) -> Finish { let c = hex(c); Finish { id, title, swatch, gray: 1., tint: [c[0] / base, c[1] / base, c[2] / base] } }
pub static DECKS: [Finish; 4] = [Finish { id: "", title: "Vinho", swatch: 0x7a2320, gray: 0., tint: [1.; 3] }, paint("verde", "Verde", 0x33473c, 0.21, 0x3f6b57), paint("azul", "Azul", 0x2f3b50, 0.21, 0x40598a), paint("preto", "Preto", 0x1d1b1b, 0.19, 0x1d1b1b)];
pub static WOODS: [Finish; 4] = [Finish { id: "", title: "Carvalho", swatch: 0xb98a5c, gray: 0., tint: [1.; 3] }, Finish { id: "clara", title: "Freixo", swatch: 0xd6c8b4, gray: 0.5, tint: [1.08, 1.10, 1.16] },
    Finish { id: "nogueira", title: "Nogueira", swatch: 0x6b452c, gray: 0.22, tint: [0.57, 0.47, 0.40] }, Finish { id: "ebano", title: "Ébano", swatch: 0x2c2827, gray: 0.55, tint: [0.27, 0.26, 0.27] }];
/// Clima: código guardado e nome na tela.
pub const AIRS: [(&str, &str); 5] = [("auto", "Do tema"), ("nada", "Nada"), ("chuva", "Chuva"), ("neve", "Neve"), ("poeira", "Poeira")];

/// Detalhes que valem em qualquer tema. O padrão é a foto como ela é.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decor { pub deck: &'static str, pub wood: &'static str, pub air: &'static str, pub bright: i32, pub warm: i32 }
impl Default for Decor { fn default() -> Self { Self { deck: "", wood: "", air: "auto", bright: 0, warm: 0 } } }
impl Decor {
    pub const KEYS: [&'static str; 5] = ["toca", "madeira", "clima", "luz_abajur", "tom_abajur"];
    pub fn get(&self, key: &str) -> String { match key { "toca" => self.deck.into(), "madeira" => self.wood.into(), "clima" => self.air.into(), "luz_abajur" => self.bright.to_string(), _ => self.warm.to_string() } }
    /// Valor desconhecido vira o padrão.
    pub fn set(&mut self, key: &str, v: &str) {
        let pick = |all: &'static [Finish]| all.iter().find(|f| f.id == v).map_or("", |f| f.id); let n = v.parse().unwrap_or(0).clamp(-100, 100);
        match key { "toca" => self.deck = pick(&DECKS), "madeira" => self.wood = pick(&WOODS), "clima" => self.air = AIRS.iter().find(|a| a.0 == v).map_or("auto", |a| a.0), "luz_abajur" => self.bright = n, "tom_abajur" => self.warm = n, _ => {} }
    }
    /// O que muda na foto. O clima fica por cima dela.
    pub(crate) fn paint(self) -> Self { Self { air: "auto", ..self } }
    pub(crate) fn plain(self) -> bool { self.paint() == Self::default() }
    pub(crate) fn sky(self, photo: Photo) -> Air { let r = photo.room(); match self.air { "nada" => Air::Nada, "chuva" => if r.pane { Air::Chuva } else { Air::Gotas }, "neve" => Air::Neve, "poeira" => Air::Poeira, _ => r.air } }
    /// Neve e chuva lá fora: a sala precisa ser redesenhada por cima delas.
    pub(crate) fn outside(self, photo: Photo) -> bool { photo.room().pane && matches!(self.sky(photo), Air::Chuva | Air::Neve) }
    /// Cor e força da luz que respira em volta do abajur.
    pub(crate) fn glow(self, base: Rgb) -> (Rgb, f32) {
        let far = if self.warm < 0 { [0.86, 0.92, 1.] } else { [1., 0.48, 0.14] }; let b = self.bright as f32 / 100.;
        (mix(base, far, self.warm.abs() as f32 / 100. * 0.7), 1. + b * if b < 0. { 0.9 } else { 0.7 })
    }
}

fn knee(c: f32) -> f32 { if c < 0.8 { c } else { 0.8 + 0.2 * (1. - ((0.8 - c) / 0.2).exp()) } }
fn finish(c: Rgb, f: &Finish, a: f32) -> Rgb { let l = lum(c); std::array::from_fn(|i| c[i] + (knee((c[i] + (l - c[i]) * f.gray) * f.tint[i]) - c[i]) * a) }
/// Pinta um ponto: `mark` diz quanto dele é toca-discos, madeira e vidro; `far` é a distância do abajur em pixels da foto.
pub(crate) struct Brush { deck: Option<&'static Finish>, wood: Option<&'static Finish>, bright: f32, warm: f32 }
impl Brush {
    pub fn new(d: Decor) -> Self { let of = |id: &str, all: &'static [Finish]| all.iter().find(|f| !id.is_empty() && f.id == id); Self { deck: of(d.deck, &DECKS), wood: of(d.wood, &WOODS), bright: d.bright as f32 / 100., warm: d.warm as f32 / 100. } }
    pub fn lit(&self) -> bool { self.bright != 0. || self.warm != 0. }
    pub fn dab(&self, mut c: Rgb, mark: Rgb, far2: f32) -> Rgb {
        if let Some(f) = self.deck && mark[0] > 0. { c = finish(c, f, mark[0]) }
        if let Some(f) = self.wood && mark[1] > 0. { c = finish(c, f, mark[1]) }
        if self.lit() { // a luz cai com a distância e não chega do lado de fora da janela
            let f = (1. - mark[2]) / (1. + far2 / 384_400.); let t = self.warm.abs() * (f * 1.15).min(1.);
            if self.warm < 0. { let l = lum(c); c = mix(c, [l; 3], 0.5 * t) } // luz fria tira o laranja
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
    fn detalhes_vao_e_voltam() {
        let mut d = Decor::default(); for (k, v) in Decor::KEYS.iter().zip(["verde", "ebano", "neve", "-40", "250"]) { d.set(k, v) }
        assert_eq!((d.deck, d.wood, d.air, d.bright, d.warm), ("verde", "ebano", "neve", -40, 100));
        let mut e = Decor::default(); for k in Decor::KEYS { e.set(k, &d.get(k)) } assert_eq!(d, e);
        for k in Decor::KEYS { e.set(k, "???") } assert_eq!(e, Decor::default());
    }
    #[test]
    fn sem_mudanca_a_foto_fica_igual() { let c = [0.9, 0.5, 0.2]; assert_eq!(Brush::new(Decor::default()).dab(c, [1.; 3], 0.), c); assert!(Decor { air: "neve", ..Default::default() }.plain()) }
    #[test]
    fn luz_do_abajur_vai_para_o_lado_certo() {
        let c = [0.6, 0.45, 0.3]; let go = |bright, warm| Brush::new(Decor { bright, warm, ..Default::default() }).dab(c, [0.; 3], 0.);
        assert!(go(-100, 0)[0] < c[0] && go(100, 0)[0] > c[0]); assert!(go(0, 100)[2] < c[2] && go(0, -100)[2] / go(0, -100)[0] > c[2] / c[0]);
        assert_eq!(Brush::new(Decor { bright: -100, ..Default::default() }).dab(c, [0., 0., 1.], 0.), c, "lá fora não muda");
    }
    #[test]
    fn automatico_segue_a_hora() { assert_eq!([5, 6, 15, 16, 17, 18, 23].map(now), ["noite", "manha", "manha", "dourada", "dourada", "noite", "noite"]); }
    #[test]
    fn clima_depende_da_foto() {
        let d = |air| Decor { air, ..Default::default() };
        assert_eq!((d("auto").sky(Photo::Neve), d("chuva").sky(Photo::Noite), d("chuva").sky(Photo::Cidade), d("nada").sky(Photo::Chuva)), (Air::Neve, Air::Gotas, Air::Chuva, Air::Nada));
        assert!(d("neve").outside(Photo::Cidade) && !d("neve").outside(Photo::Noite) && !d("poeira").outside(Photo::Neve));
        assert_eq!(look("cidade").0, Photo::Cidade); assert_eq!(look("???").0, Photo::Noite);
    }
}
