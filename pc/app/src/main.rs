#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod awake;
mod app;
mod bar;
mod cli;
mod editor;
mod fullscreen;
mod clock;
mod fake;
mod fonts;
mod icons;
mod library;
mod morph;
mod onboarding;
mod platform;
mod wall;
mod settings;
mod single;
mod theme;

use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use base::Notify;
use egui::{IconData, ViewportBuilder, vec2};
use cloud::Cloud;
use sound::Players;

fn main() -> eframe::Result {
    if let Some(code) = cli::run() {
        std::process::exit(code);
    }

    let photo_dir = parse_photo_arg();
    let open_arg = if photo_dir.is_none() { cli::parse_open_arg() } else { None };
    let fake_env = std::env::var("DISCKO_FAKE").ok().as_deref() == Some("1");

    let egui_ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let activate_flag = Arc::new(AtomicBool::new(false));
    let pending_open: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(open_arg.clone()));

    // A single instance (skipped in `--photo` mode so it doesn't clash with an open one)
    let instance_guard = if photo_dir.is_none() {
        let flag = Arc::clone(&activate_flag);
        let slot = Arc::clone(&egui_ctx_slot);
        let open_slot = Arc::clone(&pending_open);
        match single::acquire(open_arg.as_deref(), move |path| {
            if let Some(p) = path {
                if let Ok(mut g) = open_slot.lock() {
                    *g = Some(p);
                }
            }
            flag.store(true, Ordering::SeqCst);
            if let Ok(g) = slot.lock() {
                if let Some(ctx) = g.as_ref() {
                    ctx.request_repaint();
                }
            }
        }) {
            Some(guard) => Some(guard),
            None => return Ok(()),
        }
    } else {
        None
    };

    let notify_slot = Arc::clone(&egui_ctx_slot);
    let notify: Notify = Arc::new(move || {
        if let Ok(g) = notify_slot.lock() {
            if let Some(ctx) = g.as_ref() {
                ctx.request_repaint();
            }
        }
    });

    let cloud = Cloud::start(Arc::clone(&notify));
    base::language::choose(&cloud.pref("idioma").unwrap_or_default());
    let players = Players::start(notify);

    let mut viewport = ViewportBuilder::default()
        .with_title("Discko")
        .with_app_id("discko")
        .with_min_inner_size(vec2(360.0, 360.0));

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    if photo_dir.is_some() {
        viewport = viewport
            .with_inner_size(vec2(1440.0, 900.0))
            .with_decorations(false)
            .with_resizable(true);
    } else {
        let saved_w = cloud
            .pref("win_w")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|&w| (360.0..=7680.0).contains(&w))
            .unwrap_or(1280.0);
        let saved_h = cloud
            .pref("win_h")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|&h| (360.0..=4320.0).contains(&h))
            .unwrap_or(760.0);
        viewport = viewport.with_inner_size(vec2(saved_w, saved_h));
        // the position is applied on the first frame, by `restore_place`
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    let startup = app::StartupConfig {
        photo_dir,
        fake_env,
        activate_flag,
        pending_open,
        egui_ctx_slot,
        players,
        cloud,
    };

    let done = eframe::run_native(
        "Discko",
        options,
        Box::new(move |cc| Ok(Box::new(app::DisckoApp::new(cc, startup)))),
    );
    // new version: only opens after releasing the single instance lock
    drop(instance_guard);
    cloud::relaunch();
    done
}

fn parse_photo_arg() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--photo" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

fn load_window_icon() -> Option<IconData> {
    let bytes = include_bytes!("../resources/discko.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_ms_basic() {
        assert_eq!(theme::format_ms(0), "0:00");
        assert_eq!(theme::format_ms(5_000), "0:05");
        assert_eq!(theme::format_ms(114_000), "1:54");
        assert_eq!(theme::format_ms(240_000), "4:00");
    }

    #[test]
    fn local_time_pt_br_date() {
        let t = clock::LocalTime {
            hour: 21,
            minute: 45,
            second: 10,
            weekday: 3,
            day: 30,
            month: 12,
        };
        assert_eq!(t.hh_mm_24(), "21:45");
        assert_eq!(t.date_pt_br(), "quarta-feira, 30 de dezembro");
        assert_eq!(t.secs_until_next_minute(), 50);
    }

    #[test]
    fn embedded_icon_decodes_256() {
        let icon = load_window_icon().expect("the embedded icon should decode");
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }

    #[test]
    fn fake_data_playback_commands() {
        let mut f = fake::FakeData::new();
        assert!(f.playback.playing);
        f.send(base::Command::PlayPause);
        assert!(!f.playback.playing);
        f.send(base::Command::Volume(42));
        assert_eq!(f.playback.volume, Some(42));
        f.send(base::Command::Repeat(base::Repeat::One));
        assert_eq!(f.playback.repeat, Some(base::Repeat::One));
    }
}

