//! Installed and stock themes catalog. Port of `mac/Studio.swift`.
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use base::{Pixels, Verse, tr, tr1};
use egui::{ColorImage, Rect, pos2, vec2};

use crate::{
    pack::{self, Pack},
    paint::{Raw, hex, mix, resample},
    scenes::{self, Photo},
    zip::Zip,
};

/// Embedded stock themes from `mac/themes/`, in the exact same `.disckotheme` format as community themes.
pub fn stock_packs() -> &'static [Arc<Pack>] {
    static STOCK: OnceLock<Vec<Arc<Pack>>> = OnceLock::new();
    STOCK.get_or_init(|| {
        let mut out = Vec::new();
        let treehouse: &[(&str, &[u8])] = &[
            ("theme.json", include_bytes!("../../../mac/themes/discko-treehouse/theme.json")),
            ("wide.webp", include_bytes!("../../../mac/themes/discko-treehouse/wide.webp")),
            ("tall.webp", include_bytes!("../../../mac/themes/discko-treehouse/tall.webp")),
        ];
        if let Ok(p) = Pack::from_embedded(treehouse, true) {
            out.push(Arc::new(p));
        }
        let spaceship: &[(&str, &[u8])] = &[
            ("theme.json", include_bytes!("../../../mac/themes/discko-spaceship/theme.json")),
            ("wide.webp", include_bytes!("../../../mac/themes/discko-spaceship/wide.webp")),
            ("tall.webp", include_bytes!("../../../mac/themes/discko-spaceship/tall.webp")),
        ];
        if let Ok(p) = Pack::from_embedded(spaceship, true) {
            out.push(Arc::new(p));
        }
        out
    })
}

/// Checks whether raw image bytes belong to the app's built-in scenes or stock themes (so they aren't re-exported).
pub fn is_app_photo(data: &[u8]) -> bool {
    for p in stock_packs() {
        if p.embedded.values().any(|b| b.as_ref() == data) {
            return true;
        }
    }
    for ph in [Photo::Morning, Photo::Night, Photo::Rain, Photo::Golden, Photo::Snow, Photo::City] {
        let r = ph.room();
        if r.wide.0 == data || r.tall.0 == data {
            return true;
        }
    }
    false
}

/// Raw bytes of a built-in scene photo (`wide.webp` or `tall.webp`).
pub fn builtin_photo_bytes(theme_id: &str, name: &str) -> Result<Vec<u8>, String> {
    let t = scenes::THEMES
        .iter()
        .find(|x| x.id == theme_id)
        .unwrap_or(&scenes::THEMES[3]);
    let r = t.photo.room();
    if name.starts_with("tall") {
        Ok(r.tall.0.to_vec())
    } else if name.starts_with("wide") {
        Ok(r.wide.0.to_vec())
    } else {
        Err(tr1("Falta a imagem “{}”.", name))
    }
}

/// Default themes folder (`DISCKO_THEMES` env var overrides for tests).
pub fn themes_dir(config_dir: &Path) -> PathBuf {
    if let Some(d) = std::env::var_os("DISCKO_THEMES").filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    config_dir.join("temas")
}

/// Summary of any selectable theme (built-in, stock, or user-installed) for Settings and Bar UI.
#[derive(Clone, Debug)]
pub struct ThemeItem {
    pub id: String,
    pub title: String,
    pub swatch: [u32; 2],
    pub pack: Option<Arc<Pack>>,
    pub stock: bool,
}

pub struct Catalog {
    pub home: PathBuf,
    pub list: Vec<Arc<Pack>>,
    pub broken: Vec<(String, String)>,
    badges: HashMap<String, ColorImage>,
    /// Last scanned snapshot of `(folder_name, mtime, size)` for cheap polling without OS watcher bloat.
    fingerprint: String,
}

impl Catalog {
    pub fn new(home: PathBuf) -> Self {
        let mut c = Self {
            home,
            list: Vec::new(),
            broken: Vec::new(),
            badges: HashMap::new(),
            fingerprint: String::new(),
        };
        c.reload();
        c
    }

    /// Scans `home` for valid theme folders (up to 200). Keeps last valid copy of a folder if it is saved halfway.
    pub fn reload(&mut self) {
        self.fingerprint = dir_fingerprint(&self.home);
        let mut names: Vec<String> = fs::read_dir(&self.home)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| pack::valid_id(n))
            .collect();
        names.sort();
        names.truncate(200);

        let mut out = Vec::new();
        let mut bad = Vec::new();
        for n in names {
            let path = self.home.join(&n);
            match Pack::from_folder(&path) {
                Ok(mut p) => {
                    p.id = n;
                    out.push(Arc::new(p));
                }
                Err(err) => {
                    bad.push((n.clone(), err));
                    if let Some(was) = self.list.iter().find(|p| p.id == n) {
                        out.push(Arc::clone(was));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.list = out;
        self.broken = bad;
    }

    /// Returns true if the themes folder changed on disk and reloads it. Cheap when folder doesn't exist.
    pub fn poll_changes(&mut self) -> bool {
        let fp = dir_fingerprint(&self.home);
        if fp != self.fingerprint {
            self.reload();
            true
        } else {
            false
        }
    }

    /// All themes shown in Settings & Bar: built-in 11 + stock (Treehouse, Spaceship) + user-installed.
    pub fn shown(&self) -> Vec<ThemeItem> {
        let mut out: Vec<ThemeItem> = scenes::THEMES
            .iter()
            .map(|t| ThemeItem {
                id: t.id.to_string(),
                title: tr(t.title).to_string(),
                swatch: t.swatch,
                pack: None,
                stock: false,
            })
            .collect();
        for p in stock_packs().iter().chain(self.list.iter()) {
            out.push(ThemeItem {
                id: format!("tema:{}", p.id),
                title: if p.stock { tr(&p.name).to_string() } else { p.name.clone() },
                swatch: p.swatch,
                pack: Some(Arc::clone(p)),
                stock: p.stock,
            });
        }
        out
    }

    /// Looks up a stock or installed pack by full theme ID (`"tema:<id>"`) or bare pack ID.
    pub fn find(&self, id: &str) -> Option<Arc<Pack>> {
        let bare = id.strip_prefix("tema:").unwrap_or(id);
        stock_packs()
            .iter()
            .chain(self.list.iter())
            .find(|p| p.id == bare)
            .cloned()
    }

    /// Installs a `.disckotheme` file or folder into `self.home`, copying only what `theme.json` mentions.
    pub fn install(&mut self, source: &Path) -> Result<Arc<Pack>, String> {
        let meta = fs::symlink_metadata(source).map_err(|_| tr("Não encontrei esse tema.").to_string())?;
        if meta.file_type().is_symlink() {
            let name = source.file_name().and_then(|s| s.to_str()).unwrap_or("");
            return Err(tr1("O tema tem um atalho no lugar de um arquivo (“{}”).", name));
        }
        let is_dir = meta.is_dir();
        let p = Pack::open(source)?;
        let z = if is_dir {
            None
        } else {
            let name = source.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let data = pack::slurp(source, crate::zip::MOST, name)?
                .ok_or_else(|| tr("Não encontrei esse tema.").to_string())?;
            Some(Zip::parse(data)?)
        };
        self.save(&p, |n| {
            let bytes = match &z {
                Some(z) => z.read(n)?,
                None => pack::slurp(&source.join(n), crate::zip::EACH, n)?,
            }
            .ok_or_else(|| tr1("Falta a imagem “{}”.", n))?;
            let is_mask = p.wide.as_ref().and_then(|l| l.mask.as_deref()) == Some(n)
                || p.tall.as_ref().and_then(|l| l.mask.as_deref()) == Some(n);
            pack::check_picture(&bytes, n, is_mask)?;
            Ok(bytes)
        })
    }

    /// Saves a pack into `self.home/<id>` atomically and reloads the catalog.
    pub fn save<F>(&mut self, p: &Pack, read: F) -> Result<Arc<Pack>, String>
    where
        F: FnMut(&str) -> Result<Vec<u8>, String>,
    {
        let dest = self.home.join(&p.id);
        let files = p.bundle(read)?;
        Pack::write_folder(&files, &dest)?;
        self.reload();
        let saved = Arc::new(Pack::from_folder(&dest)?);
        Ok(saved)
    }

    /// Exports a pack to a `.disckotheme` file atomically.
    pub fn export<F>(p: &Pack, dest: &Path, read: F) -> Result<(), String>
    where
        F: FnMut(&str) -> Result<Vec<u8>, String>,
    {
        let files = p.bundle(read)?;
        let bytes = Zip::pack(&files);
        let parent = dest.parent().unwrap_or_else(|| Path::new("."));
        let _ = fs::create_dir_all(parent);
        let tmp = dest.with_extension("disckotheme.tmp");
        fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        if let Err(e) = fs::rename(&tmp, dest) {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(())
    }

    /// Generates a safe unique theme ID from a display name (e.g. `"Ana's Room"` → `"ana-s-room-3f9c2a"`).
    pub fn id_for(name: &str) -> String {
        let mut slug = String::new();
        let mut prev_dash = true;
        for ch in name.chars() {
            let mapped = deaccent(ch).to_ascii_lowercase();
            if mapped.is_ascii_lowercase() || mapped.is_ascii_digit() {
                slug.push(mapped);
                prev_dash = false;
            } else if !prev_dash {
                slug.push('-');
                prev_dash = true;
            }
            if slug.len() >= 40 {
                break;
            }
        }
        let slug = slug.trim_matches('-');
        let mut r = [0u8; 3];
        let _ = getrandom::fill(&mut r);
        let suf = format!("{:02x}{:02x}{:02x}", r[0], r[1], r[2]);
        if slug.is_empty() {
            format!("tema-{suf}")
        } else {
            format!("{slug}-{suf}")
        }
    }

    /// Circular badge thumbnail cropped around the theme's light (port of `Craft.badge`).
    pub fn badge(&mut self, p: &Pack) -> Option<&ColorImage> {
        let key = format!("{}:{}", p.id, p.mark);
        if self.badges.contains_key(&key) {
            return self.badges.get(&key);
        }
        let l = p.wide.as_ref().or(p.tall.as_ref())?;
        let bytes = p.read_file_bytes(&l.image).ok()?;
        let img = pack::decode_picture(&bytes)?.into_rgb8();
        let (iw, ih) = (img.width() as usize, img.height() as usize);
        let k = iw as f32 / l.w();
        let d = l.w().min(l.h) * 0.42;
        let c = l.light.unwrap_or_else(|| pos2(l.w() * 0.45, l.h * 0.35));
        let x = (c.x - d / 2.).clamp(0., (l.w() - d).max(0.));
        let y = (c.y - d / 2.).clamp(0., (l.h - d).max(0.));
        let crop = Rect::from_min_size(pos2(x * k, y * k), vec2(d * k, d * k));
        let px = resample(&Raw { px: &img, w: iw, h: ih, ch: 3 }, crop, 96, 96);
        if self.badges.len() > 60 {
            self.badges.clear();
        }
        self.badges.insert(key.clone(), ColorImage::new([96, 96], px));
        self.badges.get(&key)
    }

    /// Sample lyrics for the editor preview stage (port of `Craft.lyrics`).
    pub fn sample_lyrics() -> Vec<Verse> {
        let lines = [
            "A letra da música aparece aqui",
            "um verso de cada vez",
            "na parede da sua sala",
        ];
        (0..900)
            .map(|i| Verse {
                at_ms: i as u64 * 4000,
                text: tr(lines[i % 3]).to_string(),
            })
            .collect()
    }

    /// Procedural sample covers for the editor preview stage (port of `Craft.sample`).
    pub fn sample_cover(n: usize) -> Pixels {
        const SET: [(u32, u32, u32); 6] = [
            (0x1e6070, 0xf3dfb8, 0xd65c30),
            (0x782846, 0xffb060, 0xf6e7cf),
            (0x2f5d3a, 0xe8d9a0, 0xc9643f),
            (0x3b2f6b, 0xff4fc0, 0x8fd3ff),
            (0xc98a2b, 0x3a2015, 0xfff3da),
            (0x23323c, 0x9fb6c4, 0xf0c27a),
        ];
        let (ca, cb, cd) = SET[n % SET.len()];
        let (a, b, d) = (hex(ca), hex(cb), hex(cd));
        let to_u8 = |c: [f32; 3]| image::Rgba([(c[0] * 255.) as u8, (c[1] * 255.) as u8, (c[2] * 255.) as u8, 255]);
        let img = image::RgbaImage::from_fn(256, 256, |x, y| {
            let (fx, fy) = (x as f32 / 256. * 500., y as f32 / 256. * 500.);
            let col = match n % 3 {
                0 => {
                    let r = (fx - 250.).hypot(fy - 250.);
                    let mut out = a;
                    for i in 0..5 {
                        let rr = 40. + i as f32 * 40.;
                        if (r - rr).abs() < 11. {
                            out = if i % 2 == 0 { b } else { d };
                        }
                    }
                    out
                }
                1 => {
                    let mut out = a;
                    for i in 0..6 {
                        let y0 = 60. + i as f32 * 72.;
                        if fy >= y0 && fy <= y0 + 34. {
                            out = if i % 2 == 0 { b } else { d };
                        }
                    }
                    out
                }
                _ => {
                    let mut out = a;
                    if (fx - 250.).hypot(fy - 210.) <= 130. {
                        out = b;
                    }
                    // Mountain silhouette
                    let h = if fx < 190. {
                        500. - 250. * fx / 190.
                    } else if fx < 330. {
                        250. + 150. * (fx - 190.) / 140.
                    } else if fx < 420. {
                        400. - 80. * (fx - 330.) / 90.
                    } else {
                        320. + 100. * (fx - 420.) / 80.
                    };
                    if fy >= h {
                        out = mix(d, d, 0.);
                    }
                    out
                }
            };
            to_u8(col)
        });
        Arc::new(img)
    }
}

fn dir_fingerprint(dir: &Path) -> String {
    let Ok(rd) = fs::read_dir(dir) else { return String::new() };
    let mut parts: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().into_string().ok()?;
            if !pack::valid_id(&n) {
                return None;
            }
            let p = e.path();
            let tj = fs::metadata(p.join(pack::FILE)).ok();
            let mt = tj
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            let sz = tj.map_or(0, |m| m.len());
            let dir_mt = fs::metadata(&p)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            Some(format!("{n}:{mt}:{sz}:{dir_mt}"))
        })
        .collect();
    parts.sort();
    parts.join("|")
}

fn deaccent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        'ý' | 'ÿ' | 'Ý' => 'y',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bake,
        camera::Camera,
        pack::Layout,
        prompt::{Order, Part, guide_image},
    };

    #[test]
    fn stock_themes_load_and_bake() {
        let stocks = stock_packs();
        assert_eq!(stocks.len(), 2);
        assert!(stocks.iter().any(|p| p.id == "discko-treehouse"));
        assert!(stocks.iter().any(|p| p.id == "discko-spaceship"));

        let mut cat = Catalog::new(std::env::temp_dir().join("discko-empty-cat-test"));
        for p in stocks {
            assert!(p.stock);
            assert!(p.wide.is_some() && p.tall.is_some());
            let badge = cat.badge(p).expect("stock theme badge");
            assert_eq!(badge.resolution(), [96, 96]);
            for tall in [false, true] {
                let l = p.layout(tall).unwrap();
                let cam = Camera::from_layout(l, p);
                assert!(cam.own.is_some());
                let (w, h) = if tall { (540, 960) } else { (1280, 720) };
                let g = bake::Geo::new(w, h, Default::default(), cam);
                assert!(g.k > 0.0);
            }
            for img in p.images() {
                let bytes = p.read_file_bytes(&img).unwrap();
                assert!(is_app_photo(&bytes), "stock photo {img} should be recognized as app photo");
            }
        }
    }

    #[test]
    fn guide_colors_round_trip() {
        let order = Order { idea: "cozy attic".into(), tall: false, count: 4, ..Default::default() };
        let prompt = order.text();
        assert!(prompt.contains("cozy attic"));
        assert!(prompt.contains("#FF00FF"));
        assert!(!Order::fix(Part::Cover).is_empty());

        let img = guide_image(false, 4);
        let mut l = Layout::fresh(egui::vec2(img.width() as f32, img.height() as f32));
        let seen = l.read_photo(&img).expect("guide markers should be detected");
        assert_eq!(seen.shelf.len(), 4);
        assert!(seen.record.is_some());
        assert!(seen.post.is_some());
        assert!(l.sane());
    }

    #[test]
    fn catalog_install_export_and_id_generation() {
        let id = Catalog::id_for("Café & Vinil!");
        assert!(pack::valid_id(&id), "invalid generated id: {id}");
        assert!(id.starts_with("cafe-vinil-"));

        let tmp = std::env::temp_dir().join(format!("discko-cat-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let home = tmp.join("temas");
        let zip_path = tmp.join("sample.disckotheme");

        let p = Pack::from_scene("noite", "my-test-night");
        Catalog::export(&p, &zip_path, |n| builtin_photo_bytes("noite", n)).unwrap();
        let mut cat = Catalog::new(home.clone());
        let installed = cat.install(&zip_path).unwrap();
        assert_eq!(installed.id, "my-test-night");
        assert!(cat.find("tema:my-test-night").is_some());
        assert!(cat.shown().iter().any(|t| t.id == "tema:my-test-night"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
