//! Theme CLI commands (port of `mac/Checks.swift`): check, export, pack, install, guide, prompt, new, snap, whole, fit, proof.
use std::path::{Path, PathBuf};

use egui::vec2;
use room::{
    Catalog, builtin_photo_bytes,
    colors::{Kind, PixelsBuf},
    fit,
    pack::{self, Layout, Pack},
    prompt::{Order, guide_image},
    themes_dir,
};

/// Returns `Some(exit_code)` when a `--theme-*` command ran and the process should exit.
pub fn run() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 || !args[1].starts_with("--theme-") {
        return None;
    }
    let code = match args[1].as_str() {
        "--theme-check" => {
            let mut bad = 0;
            for p in args.iter().skip(2) {
                match Pack::open(Path::new(p)) {
                    Ok(t) => println!("ok   {p}: {} ({})", t.name, t.id),
                    Err(e) => {
                        bad = 1;
                        println!("error {p}: {e}");
                    }
                }
            }
            bad
        }
        "--theme-export" if args.len() == 4 => {
            let scene = &args[2];
            let out = Path::new(&args[3]);
            let p = Pack::from_scene(scene, &format!("discko-{scene}"));
            let res = if out.extension().and_then(|s| s.to_str()) == Some(pack::EXT) {
                Catalog::export(&p, out, |n| builtin_photo_bytes(scene, n))
            } else {
                p.bundle(|n| builtin_photo_bytes(scene, n))
                    .and_then(|files| Pack::write_folder(&files, out))
            };
            match res {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-pack" if args.len() == 4 => {
            let dir = Path::new(&args[2]);
            let out = Path::new(&args[3]);
            let res = Pack::from_folder(dir).and_then(|p| {
                Catalog::export(&p, out, |n| {
                    pack::slurp(&dir.join(n), room::zip::EACH, n)?
                        .ok_or_else(|| format!("missing {n}"))
                })
            });
            match res {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-install" if args.len() == 3 => {
            let home = themes_dir(&crate::platform::config_dir());
            let mut cat = Catalog::new(home);
            match cat.install(Path::new(&args[2])) {
                Ok(p) => {
                    if let Some(h) = &p.home {
                        println!("{}", h.display());
                    }
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-guide" if args.len() == 4 => {
            let kind = &args[2];
            let tall = kind == "tall";
            let count = if let Some(rest) = kind.strip_prefix("wide") {
                rest.parse::<usize>().unwrap_or(4)
            } else {
                3
            };
            let img = guide_image(tall, count);
            match pack::encode_png(&img).and_then(|b| std::fs::write(&args[3], b).map_err(|e| e.to_string())) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-prompt" if args.len() >= 3 => {
            let mut o = Order::default();
            o.idea = args[2].clone();
            o.tall = args.iter().skip(3).any(|a| a == "tall");
            println!("{}", o.text());
            0
        }
        "--theme-new" if args.len() == 4 => {
            let res = (|| -> Result<(), String> {
                let raw = std::fs::read(&args[2]).map_err(|e| e.to_string())?;
                let (mut jpg, img) = pack::bring_picture(&raw)?;
                let mut l = Layout::fresh(vec2(img.width() as f32, img.height() as f32));
                if let Some(c) = l.read_photo(&img) {
                    if let Some(clean) = &c.image {
                        jpg = pack::encode_jpeg(clean)?;
                    }
                    println!(
                        "colors: {} on the shelf, record {}, base {}",
                        c.shelf.len(),
                        c.record.is_some(),
                        c.post.is_some()
                    );
                }
                let mut p = Pack::default();
                p.id = "test-new".into();
                p.name = "Test".into();
                if l.tall {
                    p.tall = Some(l.tidy());
                } else {
                    p.wide = Some(l.tidy());
                }
                let files = p.bundle(|_| Ok(jpg.clone()))?;
                Pack::write_folder(&files, Path::new(&args[3]))?;
                println!(
                    "paper {}, shelf {}, painted vinyl {}, k {:.4}",
                    l.blank, l.shelf_blank, l.disc.painted, l.disc.k
                );
                Ok(())
            })();
            match res {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-snap" if args.len() == 4 => {
            let res = (|| -> Result<(), String> {
                let dir = Path::new(&args[2]);
                let mut p = Pack::from_folder(dir)?;
                for slot in [&mut p.wide, &mut p.tall] {
                    if let Some(l) = slot.as_mut()
                        && let Some(img) = pack::open_picture(&dir.join(&l.image))
                    {
                        let rgba = img.into_rgba8();
                        if let Some(s) = PixelsBuf::new(&rgba, l.w(), 3840) {
                            if l.blank && let Some(q) = s.hug(&l.sleeve, Kind::Light, 14.) {
                                l.sleeve = q;
                            }
                            if l.shelf_blank {
                                l.shelf = l.shelf.iter().map(|q| s.hug(q, Kind::Light, 14.).unwrap_or(*q)).collect();
                            }
                            *l = l.tidy();
                        }
                    }
                }
                let files = p.bundle(|n| {
                    pack::slurp(&dir.join(n), room::zip::EACH, n)?
                        .ok_or_else(|| format!("missing {n}"))
                })?;
                Pack::write_folder(&files, Path::new(&args[3]))
            })();
            match res {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-whole" if args.len() == 4 => {
            let res = (|| -> Result<(), String> {
                let dir = Path::new(&args[2]);
                let mut p = Pack::from_folder(dir)?;
                let l = p.wide.as_ref().ok_or("nothing to do")?;
                let img = pack::open_picture(&dir.join(&l.image)).ok_or("nothing to do")?.into_rgba8();
                let (mut n, out_img) = l.whole(&img).ok_or("nothing to do")?;
                n.image = "wide.jpg".into();
                p.wide = Some(n.tidy());
                let jpg = pack::encode_jpeg(&out_img)?;
                let files = p.bundle(|name| {
                    if name == "wide.jpg" {
                        Ok(jpg.clone())
                    } else {
                        pack::slurp(&dir.join(name), room::zip::EACH, name)?
                            .ok_or_else(|| format!("missing {name}"))
                    }
                })?;
                Pack::write_folder(&files, Path::new(&args[3]))
            })();
            match res {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "--theme-fit" => match fit::check_fit() {
            Ok(lines) => {
                for l in lines {
                    println!("{l}");
                }
                0
            }
            Err(out) => {
                println!("{out}");
                1
            }
        },
        "--theme-proof" => match room::bake::proof() {
            Ok((pieces, wrong)) => {
                println!("{pieces} pieces compared, {wrong} different");
                if wrong == 0 { 0 } else { 1 }
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        _ => return None,
    };
    Some(code)
}

/// Parses a positional `.disckotheme` file or theme folder passed on the command line (e.g. double-click).
pub fn parse_open_arg() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--photo" {
            let _ = args.next();
            continue;
        }
        let s = a.to_string_lossy();
        if s.starts_with('-') {
            continue;
        }
        let p = PathBuf::from(&a);
        if p.exists() {
            return Some(p);
        }
    }
    None
}
