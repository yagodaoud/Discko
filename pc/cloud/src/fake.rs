//! `DISCKO_FAKE=1`: made-up account, lists, covers and lyrics, no internet. For the app and the videos.
use base::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Cursor,
    sync::{Arc, OnceLock},
};

/// (album, artist, top color, bottom color, songs)
const ALBUMS: [(&str, &str, u32, u32, [&str; 4]); 8] = [
    ("Janela Aberta", "Lia Monteiro", 0xf3b562, 0x8f3f2a, ["Café sem Pressa", "Sol na Cortina", "Domingo Comprido", "Volta pra Casa"]),
    ("Maré Baixa", "Os Faróis", 0x6fc3c0, 0x1f3c5a, ["Sal na Pele", "Barco Pequeno", "Luz do Cais", "Areia Fria"]),
    ("Concreto Morno", "Nina Vale", 0xe8697a, 0x3b1f4a, ["Sinal Vermelho", "Décimo Andar", "Última Estação", "Neon na Poça"]),
    ("Mato Alto", "Trio Capim", 0xa8c66c, 0x274b36, ["Passarinho Cedo", "Estrada de Terra", "Sombra Boa", "Chuva no Telhado"]),
    ("Vinil Riscado", "Téo Brandão", 0xf0d9a8, 0x5a3320, ["Lado B", "Agulha Gasta", "Sala de Estar", "Meia-noite e Meia"]),
    ("Céu de Papel", "Marina Sol", 0xbfd7f2, 0x5a6fb0, ["Dobradura", "Pipa Azul", "Nuvem Baixa", "Aviãozinho"]),
    ("Fogo Brando", "Banda Lamparina", 0xff9a4d, 0x6d1f2c, ["Brasa", "Panela no Fogo", "Vela Acesa", "Fim de Festa"]),
    ("Frequência", "Rádio Jardim", 0xd48cf0, 0x22206b, ["Chiado Bom", "Onda Curta", "Fita Cassete", "Fora do Ar"]),
];
const PLAYLISTS: [&str; 6] = ["Manhã devagar", "Café e vinil", "Chuva na janela", "Para se concentrar", "Sexta à noite", "Estrada"];

fn uri(kind: &str, n: usize) -> String {
    format!("spotify:{kind}:discko{n:016}")
}

/// Made-up cover: a gradient with a sun.
fn draw(top: u32, bottom: u32) -> Arc<[u8]> {
    const N: u32 = 320;
    let c = |v: u32, i: u32| ((v >> (16 - 8 * i)) & 255) as f32;
    let (x, y) = (60 + top % 190, 70 + bottom % 120);
    let img = image::RgbaImage::from_fn(N, N, |px, py| {
        let t = (px as f32 * 0.35 + py as f32) / (N as f32 * 1.35);
        let d = ((px as f32 - x as f32).powi(2) + (py as f32 - y as f32).powi(2)).sqrt();
        let sun = (64.0 - d).clamp(0.0, 1.0) * 0.85;
        let ring = if (d / 14.0).fract() < 0.08 && d > 70.0 { 0.12 } else { 0.0 };
        let mix = |i| {
            let base = c(top, i) * (1.0 - t) + c(bottom, i) * t;
            (base + (250.0 - base) * (sun + ring)) as u8
        };
        image::Rgba([mix(0), mix(1), mix(2), 255])
    });
    let mut out = Cursor::new(Vec::new());
    let _ = img.write_to(&mut out, image::ImageFormat::Png);
    out.into_inner().into()
}

fn covers() -> &'static [Arc<[u8]>] {
    static C: OnceLock<Vec<Arc<[u8]>>> = OnceLock::new();
    C.get_or_init(|| ALBUMS.iter().map(|a| draw(a.2, a.3)).collect())
}
/// Cover for any address (the fake player may send one too).
pub fn art(url: &str) -> Arc<[u8]> {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let a = &ALBUMS[(h.finish() % 8) as usize];
    draw(a.2, a.3)
}

fn track(n: usize) -> Item {
    let (a, t) = (n / 4 % 8, n % 4);
    let album = &ALBUMS[a];
    Item {
        uri: uri("track", a * 4 + t),
        title: album.4[t].into(),
        subtitle: album.1.into(),
        album: album.0.into(),
        art: Art::Bytes(covers()[a].clone()),
        kind: Kind::Track,
        duration_ms: 168_000 + (a * 11 + t * 17) as u64 * 1000,
    }
}
fn album(a: usize) -> Item {
    Item { uri: uri("album", a), title: ALBUMS[a].0.into(), subtitle: format!("Álbum · {}", ALBUMS[a].1), kind: Kind::Album, duration_ms: 0, ..track(a * 4) }
}
fn artist(a: usize) -> Item {
    Item { uri: uri("artist", a), title: ALBUMS[a].1.into(), subtitle: "Artista".into(), album: ALBUMS[a].1.into(), kind: Kind::Artist, duration_ms: 0, ..track(a * 4 + 1) }
}

/// The songs of each made-up playlist.
fn mix(p: usize) -> Vec<Item> {
    (0..12 + p * 3).map(|i| track((i * (2 * p + 3) + p * 5) % 32)).collect()
}

pub fn playlists() -> Vec<Item> {
    PLAYLISTS
        .iter()
        .enumerate()
        .map(|(p, name)| Item {
            uri: uri("playlist", p),
            title: (*name).into(),
            subtitle: format!("{} músicas", mix(p).len()),
            album: (*name).into(),
            art: Art::Bytes(covers()[(p * 3 + 1) % 8].clone()),
            kind: Kind::Playlist,
            duration_ms: 0,
        })
        .collect()
}
pub fn queue() -> Vec<Item> {
    (0..12).map(|i| track((i * 5 + 2) % 32)).collect()
}
pub fn tracks(u: &str) -> Vec<Item> {
    let n: usize = u.rsplit("discko").next().and_then(|n| n.parse().ok()).unwrap_or(0);
    match u.split(':').nth(1) {
        Some("album") => (0..4).map(|t| track(n % 8 * 4 + t)).collect(),
        Some("artist") => vec![album(n % 8)],
        _ => mix(n % 6),
    }
}
pub fn find(u: &str) -> Option<Item> {
    (0..32).map(track).find(|t| t.uri == u)
}
pub fn search(q: &str) -> Vec<Item> {
    let q = q.to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let hit = |i: &Item| [&i.title, &i.subtitle, &i.album].iter().any(|s| s.to_lowercase().contains(&q));
    let mut out: Vec<Item> = (0..32).map(track).filter(|i| hit(i)).take(5).collect();
    out.extend((0..8).map(artist).filter(|i| i.title.to_lowercase().contains(&q)).take(5));
    out.extend((0..8).map(album).filter(|i| hit(i)).take(5));
    out.extend(playlists().into_iter().filter(|i| hit(i)).take(5));
    out
}
/// So the shelf doesn't start empty.
pub fn recents() -> Vec<Item> {
    (0..8).map(|a| track(a * 4 + a % 4)).collect()
}

pub fn verses(duration_ms: u64) -> Vec<Verse> {
    const LINES: [&str; 12] = [
        "A tarde entra devagar pela janela",
        "e o disco roda sem pedir licença",
        "tem café esfriando na mesa",
        "e uma luz que não quer ir embora",
        "",
        "deixa tocar mais uma vez",
        "que a pressa ficou lá fora",
        "o mundo pode esperar um pouco",
        "enquanto a agulha canta baixo",
        "",
        "se a noite vier, que venha mansa",
        "eu guardo o resto pra amanhã",
    ];
    let end = if duration_ms == 0 { 180_000 } else { duration_ms };
    (0..)
        .map(|i| (i, 6_000 + i as u64 * 4_000))
        .take_while(|&(_, at)| at + 3_000 < end.min(900_000))
        .map(|(i, at_ms)| Verse { at_ms, text: LINES[i % LINES.len()].into() })
        .collect()
}
