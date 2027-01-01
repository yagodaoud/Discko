//! Loads the system fonts at run time (Segoe UI, Linux sans-serif, SF/Arial)
//! with fallbacks for CJK and accents.

#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily, FontId};

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from("Semibold")))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from("Bold")))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let default_prop = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let loaded = discover_system_fonts();

    let mut prop_list: Vec<String> = Vec::new();
    let mut semi_list: Vec<String> = Vec::new();
    let mut bold_list: Vec<String> = Vec::new();
    let mut mono_list: Vec<String> = Vec::new();

    if let Some((data, idx)) = loaded.regular {
        defs.font_data.insert(
            "sys-regular".into(),
            Arc::new(FontData::from_blob(Arc::new(data), idx)),
        );
        prop_list.push("sys-regular".into());
    }
    if let Some((data, idx)) = loaded.semibold {
        defs.font_data.insert(
            "sys-semibold".into(),
            Arc::new(FontData::from_blob(Arc::new(data), idx)),
        );
        semi_list.push("sys-semibold".into());
    } else if defs.font_data.contains_key("sys-regular") {
        semi_list.push("sys-regular".into());
    }
    if let Some((data, idx)) = loaded.bold {
        defs.font_data.insert(
            "sys-bold".into(),
            Arc::new(FontData::from_blob(Arc::new(data), idx)),
        );
        bold_list.push("sys-bold".into());
    } else if defs.font_data.contains_key("sys-semibold") {
        bold_list.push("sys-semibold".into());
    } else if defs.font_data.contains_key("sys-regular") {
        bold_list.push("sys-regular".into());
    }
    if let Some((data, idx)) = loaded.mono {
        defs.font_data.insert(
            "sys-mono".into(),
            Arc::new(FontData::from_blob(Arc::new(data), idx)),
        );
        mono_list.push("sys-mono".into());
    }

    for (i, (data, idx)) in loaded.fallbacks.into_iter().enumerate() {
        let key = format!("sys-fallback-{i}");
        defs.font_data
            .insert(key.clone(), Arc::new(FontData::from_blob(Arc::new(data), idx)));
        prop_list.push(key.clone());
        semi_list.push(key.clone());
        bold_list.push(key.clone());
        mono_list.push(key);
    }

    // Keeps egui's built-in fonts as the last fallback
    prop_list.extend(default_prop.iter().cloned());
    semi_list.extend(default_prop.iter().cloned());
    bold_list.extend(default_prop);
    mono_list.extend(default_mono);

    defs.families.insert(FontFamily::Proportional, prop_list);
    defs.families
        .insert(FontFamily::Name(Arc::from("Semibold")), semi_list);
    defs.families
        .insert(FontFamily::Name(Arc::from("Bold")), bold_list);
    defs.families.insert(FontFamily::Monospace, mono_list);

    ctx.set_fonts(defs);
}

#[derive(Default)]
struct LoadedFonts {
    regular: Option<(Vec<u8>, u32)>,
    semibold: Option<(Vec<u8>, u32)>,
    bold: Option<(Vec<u8>, u32)>,
    mono: Option<(Vec<u8>, u32)>,
    fallbacks: Vec<(Vec<u8>, u32)>,
}

#[cfg(not(target_os = "windows"))]
fn read_first(candidates: &[(&str, u32)]) -> Option<(Vec<u8>, u32)> {
    for (p, idx) in candidates {
        if let Ok(bytes) = std::fs::read(p) {
            if !bytes.is_empty() {
                return Some((bytes, *idx));
            }
        }
    }
    None
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn read_path(p: &Path, idx: u32) -> Option<(Vec<u8>, u32)> {
    std::fs::read(p)
        .ok()
        .filter(|b| !b.is_empty())
        .map(|b| (b, idx))
}

#[cfg(target_os = "windows")]
fn discover_system_fonts() -> LoadedFonts {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let fonts = root.join("Fonts");

    let pick = |names: &[&str]| -> Option<(Vec<u8>, u32)> {
        for n in names {
            if let Some(f) = read_path(&fonts.join(n), 0) {
                return Some(f);
            }
        }
        None
    };

    let mut out = LoadedFonts {
        regular: pick(&["segoeui.ttf", "arial.ttf"]),
        semibold: pick(&["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]),
        bold: pick(&["segoeuib.ttf", "seguisb.ttf", "arialbd.ttf"]),
        mono: pick(&["consola.ttf", "lucon.ttf"]),
        fallbacks: Vec::new(),
    };

    // Fallback for CJK (Japanese, Chinese, Korean) and symbols
    if let Some(cjk) = pick(&["YuGothR.ttc", "meiryo.ttc", "msyh.ttc", "malgun.ttf"]) {
        out.fallbacks.push(cjk);
    }
    if let Some(sym) = pick(&["seguisym.ttf"]) {
        out.fallbacks.push(sym);
    }
    out
}

#[cfg(target_os = "linux")]
fn discover_system_fonts() -> LoadedFonts {
    fn fc_match(pattern: &str) -> Option<PathBuf> {
        let out = std::process::Command::new("fc-match")
            .args(["-f", "%{file}\n", pattern])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8(out.stdout).ok()?;
        let line = s.lines().next()?.trim();
        if line.is_empty() {
            None
        } else {
            Some(PathBuf::from(line))
        }
    }

    let mut seen: Vec<PathBuf> = Vec::new();
    let mut load_fc_or = |pattern: &str, fallbacks: &[&str]| -> Option<(Vec<u8>, u32)> {
        if let Some(p) = fc_match(pattern) {
            if let Some(f) = read_path(&p, 0) {
                seen.push(p);
                return Some(f);
            }
        }
        for p in fallbacks {
            let pb = PathBuf::from(p);
            if let Some(f) = read_path(&pb, 0) {
                seen.push(pb);
                return Some(f);
            }
        }
        None
    };

    let regular = load_fc_or(
        "sans-serif:weight=regular",
        &[
            "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ],
    );
    let semibold = load_fc_or(
        "sans-serif:weight=demibold",
        &[
            "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ],
    );
    let bold = load_fc_or(
        "sans-serif:weight=bold",
        &[
            "/usr/share/fonts/truetype/inter/Inter-Bold.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ],
    );
    let mono = load_fc_or(
        "monospace:weight=regular",
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
        ],
    );

    let mut fallbacks = Vec::new();
    for pat in ["sans-serif:lang=ja", "sans-serif:lang=zh-cn", "sans-serif:lang=ko"] {
        if let Some(p) = fc_match(pat) {
            if !seen.contains(&p) {
                if let Some(f) = read_path(&p, 0) {
                    seen.push(p);
                    fallbacks.push(f);
                    break;
                }
            }
        }
    }
    if fallbacks.is_empty() {
        if let Some(f) = read_first(&[
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
            ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 0),
            ("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc", 0),
            ("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf", 0),
        ]) {
            fallbacks.push(f);
        }
    }

    LoadedFonts {
        regular,
        semibold,
        bold,
        mono,
        fallbacks,
    }
}

#[cfg(target_os = "macos")]
fn discover_system_fonts() -> LoadedFonts {
    let regular = read_first(&[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 0),
        ("/System/Library/Fonts/SFNS.ttf", 0),
        ("/System/Library/Fonts/Supplemental/Arial.ttf", 0),
    ]);
    let semibold = read_first(&[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 10),
        ("/System/Library/Fonts/Supplemental/Arial Bold.ttf", 0),
    ]);
    let bold = read_first(&[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 1),
        ("/System/Library/Fonts/Supplemental/Arial Bold.ttf", 0),
    ]);
    let mono = read_first(&[
        ("/System/Library/Fonts/Menlo.ttc", 0),
        ("/System/Library/Fonts/SFNSMono.ttf", 0),
    ]);
    let mut fallbacks = Vec::new();
    if let Some(cjk) = read_first(&[
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
    ]) {
        fallbacks.push(cjk);
    }
    LoadedFonts {
        regular,
        semibold,
        bold,
        mono,
        fallbacks,
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn discover_system_fonts() -> LoadedFonts {
    LoadedFonts::default()
}
