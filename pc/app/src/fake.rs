//! Stand-in data for `--photo` and for `DISCKO_FAKE=1` while `sound`/`cloud` are empty.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use base::{Art, Command, Item, Kind, Load, Playback, Pixels, Repeat, Track, Verse};
use cloud::Login;
use sound::Source;

pub struct FakeData {
    pub playback: Playback,
    pub sources: Vec<Source>,
    pub chosen_source: Option<String>,
    pub login: Login,
    pub playlists: Vec<Item>,
    pub queue: Vec<Item>,
    pub recents: Vec<Item>,
    pub playlist_tracks: Vec<Item>,
    pub lyrics: Vec<Verse>,
    pub covers: HashMap<Art, Pixels>,
    pub force_failed_tracks: bool,
    pub force_disconnected: bool,
}

impl FakeData {
    pub fn new() -> Self {
        let art_main = Art::Url("fake://cover/fim-de-tarde".into());
        let art_p1 = Art::Url("fake://cover/vinil-noturno".into());
        let art_p2 = Art::Url("fake://cover/cafe-da-manha".into());
        let art_p3 = Art::Url("fake://cover/chuva-na-janela".into());
        let art_p4 = Art::Url("fake://cover/estrada-azul".into());
        let art_p5 = Art::Url("fake://cover/neon-tokyo".into());
        let art_p6 = Art::Url("fake://cover/floresta-acustica".into());

        let mut covers = HashMap::new();
        covers.insert(art_main.clone(), make_cover([0xd9, 0x57, 0x2c], [0x59, 0x22, 0x16], [0x1c, 0x13, 0x24], CoverMotif::Sunset));
        covers.insert(art_p1.clone(), make_cover([0x5a, 0x3b, 0x7a], [0x23, 0x18, 0x38], [0xe6, 0xc7, 0x9c], CoverMotif::Grooves));
        covers.insert(art_p2.clone(), make_cover([0x47, 0x70, 0x3d], [0x24, 0x3b, 0x20], [0xd9, 0xcd, 0x9b], CoverMotif::Moon));
        covers.insert(art_p3.clone(), make_cover([0x7a, 0x2d, 0x45], [0x38, 0x15, 0x24], [0xe8, 0xc9, 0x99], CoverMotif::Hills));
        covers.insert(art_p4.clone(), make_cover([0x24, 0x6c, 0x78], [0x13, 0x34, 0x3f], [0xd4, 0xd1, 0xa5], CoverMotif::Grooves));
        covers.insert(art_p5.clone(), make_cover([0xc9, 0x38, 0x91], [0x2e, 0x1e, 0x66], [0x70, 0xf0, 0xff], CoverMotif::Sunset));
        covers.insert(art_p6.clone(), make_cover([0x3b, 0x6e, 0x52], [0x1a, 0x30, 0x26], [0xf2, 0xbe, 0x72], CoverMotif::Hills));

        let playback = Playback {
            track: Some(Track {
                key: "spotify:track:fimdetarde01".into(),
                title: "Fim de Tarde".into(),
                artist: "Banda Exemplo".into(),
                album: "Maré Alta".into(),
                art: art_main.clone(),
                duration_ms: 240_000,
            }),
            playing: true,
            position_ms: 114_000,
            at: Instant::now(),
            volume: Some(74),
            shuffle: Some(true),
            repeat: Some(Repeat::All),
            can_seek: true,
            app: "Spotify".into(),
            spotify: true,
        };

        let sources = vec![
            Source { id: "spotify".into(), name: "Spotify".into() },
            Source { id: "spotifast".into(), name: "Spotifast".into() },
            Source { id: "vlc".into(), name: "VLC Media Player".into() },
        ];

        let playlists = vec![
            Item {
                uri: "spotify:playlist:vinilnoturno".into(),
                title: "Vinil Noturno".into(),
                subtitle: "42 músicas · MPB e Jazz".into(),
                album: String::new(),
                art: art_p1.clone(),
                kind: Kind::Playlist,
                duration_ms: 0,
            },
            Item {
                uri: "spotify:playlist:cafedamanha".into(),
                title: "Café da Manhã".into(),
                subtitle: "28 músicas · Acústico".into(),
                album: String::new(),
                art: art_p2.clone(),
                kind: Kind::Playlist,
                duration_ms: 0,
            },
            Item {
                uri: "spotify:playlist:chuvanajanela".into(),
                title: "Chuva na Janela".into(),
                subtitle: "35 músicas · Lo-fi e Soul".into(),
                album: String::new(),
                art: art_p3.clone(),
                kind: Kind::Playlist,
                duration_ms: 0,
            },
            Item {
                uri: "spotify:playlist:estradaazul".into(),
                title: "Estrada Azul".into(),
                subtitle: "51 músicas · Indie Brasil".into(),
                album: String::new(),
                art: art_p4.clone(),
                kind: Kind::Playlist,
                duration_ms: 0,
            },
            Item {
                uri: "spotify:playlist:neontokyo".into(),
                title: "Noite em Tóquio · 夜".into(),
                subtitle: "19 músicas · City Pop".into(),
                album: String::new(),
                art: art_p5.clone(),
                kind: Kind::Playlist,
                duration_ms: 0,
            },
            Item {
                uri: "spotify:playlist:floresta".into(),
                title: "Sessão na Varanda".into(),
                subtitle: "24 músicas · Bossa Nova".into(),
                album: String::new(),
                art: art_p6.clone(),
                kind: Kind::Playlist,
                duration_ms: 0,
            },
        ];

        let playlist_tracks = vec![
            Item { uri: "spotify:track:fimdetarde01".into(), title: "Fim de Tarde".into(), subtitle: "Banda Exemplo".into(), album: "Maré Alta".into(), art: art_main.clone(), kind: Kind::Track, duration_ms: 240_000 },
            Item { uri: "spotify:track:t02".into(), title: "Brisa do Litoral".into(), subtitle: "Clara Monteiro".into(), album: "Horizonte".into(), art: art_p4.clone(), kind: Kind::Track, duration_ms: 214_000 },
            Item { uri: "spotify:track:t03".into(), title: "Sombra no Tapete".into(), subtitle: "Quarteto Sul".into(), album: "Sala Quente".into(), art: art_p1.clone(), kind: Kind::Track, duration_ms: 268_000 },
            Item { uri: "spotify:track:t04".into(), title: "Chuva Mansa em Julho".into(), subtitle: "Lucas & Os Girassóis".into(), album: "Tarde Cinza".into(), art: art_p3.clone(), kind: Kind::Track, duration_ms: 196_000 },
            Item { uri: "spotify:track:t05".into(), title: "Café Passado na Hora".into(), subtitle: "Marina Duarte".into(), album: "Domingo".into(), art: art_p2.clone(), kind: Kind::Track, duration_ms: 183_000 },
            Item { uri: "spotify:track:t06".into(), title: "Luz de Neon na Paulista".into(), subtitle: "Sintetiza".into(), album: "Madrugada".into(), art: art_p5.clone(), kind: Kind::Track, duration_ms: 251_000 },
            Item { uri: "spotify:track:t07".into(), title: "Vento nas Folhas".into(), subtitle: "Trio da Serra".into(), album: "Varanda".into(), art: art_p6.clone(), kind: Kind::Track, duration_ms: 229_000 },
            Item { uri: "spotify:track:t08".into(), title: "Último Bonde".into(), subtitle: "Banda Exemplo".into(), album: "Maré Alta".into(), art: art_main.clone(), kind: Kind::Track, duration_ms: 274_000 },
            Item { uri: "spotify:track:t09".into(), title: "Agulha no Sulco".into(), subtitle: "Vinicius Prado".into(), album: "33 RPM".into(), art: art_p1.clone(), kind: Kind::Track, duration_ms: 205_000 },
            Item { uri: "spotify:track:t10".into(), title: "Horizonte Vermelho".into(), subtitle: "Clara Monteiro".into(), album: "Horizonte".into(), art: art_p4.clone(), kind: Kind::Track, duration_ms: 238_000 },
        ];

        let queue = playlist_tracks[1..7].to_vec();
        let recents = vec![
            Item { uri: "spotify:album:marealta".into(), title: "Maré Alta".into(), subtitle: "Banda Exemplo".into(), album: "Maré Alta".into(), art: art_main, kind: Kind::Album, duration_ms: 240_000 },
            Item { uri: "spotify:album:salaquente".into(), title: "Sala Quente".into(), subtitle: "Quarteto Sul".into(), album: "Sala Quente".into(), art: art_p1, kind: Kind::Album, duration_ms: 268_000 },
            Item { uri: "spotify:album:domingo".into(), title: "Domingo".into(), subtitle: "Marina Duarte".into(), album: "Domingo".into(), art: art_p2, kind: Kind::Album, duration_ms: 183_000 },
            Item { uri: "spotify:album:tardecinza".into(), title: "Tarde Cinza".into(), subtitle: "Lucas & Os Girassóis".into(), album: "Tarde Cinza".into(), art: art_p3, kind: Kind::Album, duration_ms: 196_000 },
            Item { uri: "spotify:album:horizonte".into(), title: "Horizonte".into(), subtitle: "Clara Monteiro".into(), album: "Horizonte".into(), art: art_p4, kind: Kind::Album, duration_ms: 214_000 },
        ];

        let lyrics = vec![
            Verse { at_ms: 95_000, text: "A luz da sala baixa devagar".into() },
            Verse { at_ms: 108_000, text: "Enquanto o disco gira sem pressa de acabar".into() },
            Verse { at_ms: 120_000, text: "O fim de tarde pinta a parede de dourado".into() },
            Verse { at_ms: 134_000, text: "E cada nota fica no ar".into() },
        ];

        Self {
            playback,
            sources,
            chosen_source: None,
            login: Login::On,
            playlists,
            queue,
            recents,
            playlist_tracks,
            lyrics,
            covers,
            force_failed_tracks: false,
            force_disconnected: false,
        }
    }

    pub fn login_state(&self) -> Login {
        if self.force_disconnected {
            Login::Off
        } else {
            self.login.clone()
        }
    }

    pub fn send(&mut self, cmd: Command) {
        match cmd {
            Command::PlayPause => {
                let pos = self.playback.position();
                self.playback.position_ms = pos;
                self.playback.at = Instant::now();
                self.playback.playing = !self.playback.playing;
            }
            Command::Next => {
                if let Some(next) = self.queue.first().cloned() {
                    self.queue.rotate_left(1);
                    self.play_item(&next);
                }
            }
            Command::Previous => {
                if let Some(prev) = self.queue.last().cloned() {
                    self.queue.rotate_right(1);
                    self.play_item(&prev);
                }
            }
            Command::Seek(ms) => {
                self.playback.position_ms = ms;
                self.playback.at = Instant::now();
            }
            Command::Volume(v) => {
                self.playback.volume = Some(v.min(100));
            }
            Command::Shuffle(on) => {
                self.playback.shuffle = Some(on);
            }
            Command::Repeat(r) => {
                self.playback.repeat = Some(r);
            }
            Command::Play(uri) => {
                if let Some(item) = self
                    .playlist_tracks
                    .iter()
                    .chain(self.recents.iter())
                    .find(|i| i.uri == uri)
                    .cloned()
                {
                    self.play_item(&item);
                }
            }
            Command::Open => {}
        }
    }

    pub fn play_item(&mut self, item: &Item) {
        self.playback.track = Some(Track {
            key: item.uri.clone(),
            title: item.title.clone(),
            artist: item.subtitle.clone(),
            album: if item.album.is_empty() {
                item.title.clone()
            } else {
                item.album.clone()
            },
            art: item.art.clone(),
            duration_ms: if item.duration_ms > 0 {
                item.duration_ms
            } else {
                215_000
            },
        });
        self.playback.position_ms = 0;
        self.playback.at = Instant::now();
        self.playback.playing = true;
    }

    pub fn search(&self, q: &str) -> Load<Vec<Item>> {
        let q_low = q.to_lowercase();
        let out: Vec<Item> = self
            .playlist_tracks
            .iter()
            .chain(self.playlists.iter())
            .filter(|i| {
                i.title.to_lowercase().contains(&q_low)
                    || i.subtitle.to_lowercase().contains(&q_low)
                    || i.album.to_lowercase().contains(&q_low)
            })
            .cloned()
            .collect();
        Load::Ready(out)
    }

    pub fn tracks(&self, _uri: &str) -> Load<Vec<Item>> {
        if self.force_failed_tracks {
            Load::Failed("O Spotify não respondeu. Confira sua conexão.".into())
        } else {
            Load::Ready(self.playlist_tracks.clone())
        }
    }

    pub fn cover(&self, art: &Art) -> Option<Pixels> {
        self.covers.get(art).cloned()
    }
}

#[derive(Clone, Copy)]
enum CoverMotif {
    Sunset,
    Grooves,
    Moon,
    Hills,
}

fn make_cover(top: [u8; 3], bot: [u8; 3], fg: [u8; 3], motif: CoverMotif) -> Pixels {
    let size = 160u32;
    let mut img = image::RgbaImage::new(size, size);
    let s = size as f32;
    for y in 0..size {
        let ty = y as f32 / s;
        for x in 0..size {
            let tx = x as f32 / s;
            let mut r = top[0] as f32 * (1.0 - ty) + bot[0] as f32 * ty;
            let mut g = top[1] as f32 * (1.0 - ty) + bot[1] as f32 * ty;
            let mut b = top[2] as f32 * (1.0 - ty) + bot[2] as f32 * ty;

            let dx = tx - 0.5;
            let dy = ty - 0.48;
            let dist = (dx * dx + dy * dy).sqrt();

            let blend = match motif {
                CoverMotif::Sunset => {
                    if dist < 0.28 {
                        if ty > 0.54 && ((ty * 34.0) as i32) % 2 == 0 {
                            0.18
                        } else {
                            0.88
                        }
                    } else {
                        0.0
                    }
                }
                CoverMotif::Grooves => {
                    let ring = (dist * 46.0).sin();
                    if dist > 0.08 && dist < 0.42 && ring > 0.55 {
                        0.72
                    } else {
                        0.0
                    }
                }
                CoverMotif::Moon => {
                    if dist < 0.22 {
                        0.85
                    } else if ty > 0.62 && ((ty * 26.0) as i32) % 2 == 0 {
                        0.32
                    } else {
                        0.0
                    }
                }
                CoverMotif::Hills => {
                    let h1 = 0.64 + (tx * 6.0).sin() * 0.06;
                    let h2 = 0.76 + (tx * 4.5 + 1.4).cos() * 0.05;
                    let sun = ((tx - 0.72).powi(2) + (ty - 0.26).powi(2)).sqrt();
                    if sun < 0.09 {
                        0.9
                    } else if ty > h2 {
                        0.45
                    } else if ty > h1 {
                        0.22
                    } else {
                        0.0
                    }
                }
            };

            r = r * (1.0 - blend) + fg[0] as f32 * blend;
            g = g * (1.0 - blend) + fg[1] as f32 * blend;
            b = b * (1.0 - blend) + fg[2] as f32 * blend;
            img.put_pixel(x, y, image::Rgba([r as u8, g as u8, b as u8, 255]));
        }
    }
    Arc::new(img)
}

