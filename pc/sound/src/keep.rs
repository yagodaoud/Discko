//! The last track, in a small file: Discko opens with it on the platter, even with the music app closed.
use crate::{apps, core::Reading};
use base::*;
use std::{fs, path::{Path, PathBuf}, time::Instant};

/// Discko's data folder for this person.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn folder() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(target_os = "windows") { return var("APPDATA").map(|p| p.join("Discko")); }
    var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))).map(|p| p.join("discko"))
}

fn write(p: &Path, data: &[u8]) -> std::io::Result<()> { let t = p.with_extension("novo"); fs::write(&t, data)?; fs::rename(&t, p) }

/// `art`: whether the cover changed since last time.
pub fn save(dir: &Path, r: &Reading, position: u64, art: bool) -> std::io::Result<()> {
    let Some(t) = &r.play.track else { return Ok(()) };
    fs::create_dir_all(dir)?;
    let cover = match &t.art {
        Art::Url(u) => format!("url {u}"),
        Art::File(f) => format!("arquivo {}", f.display()),
        Art::Bytes(b) => { if art { write(&dir.join("ultima.capa"), b)?; } "bytes".into() }
        Art::None => String::new(),
    };
    let lines = [&r.id, &r.launch, &t.key, &t.title, &t.artist, &t.album, &t.duration_ms.to_string(), &position.to_string(), &cover].map(|s| s.replace(['\n', '\r'], " "));
    write(&dir.join("ultima.txt"), lines.join("\n").as_bytes())
}

pub fn load(dir: &Path) -> Option<Reading> {
    let text = fs::read_to_string(dir.join("ultima.txt")).ok()?;
    let f: Vec<&str> = text.split('\n').collect();
    let [id, launch, key, title, artist, album, duration, position, cover] = f[..] else { return None };
    if title.is_empty() { return None; }
    let art = match cover.split_once(' ') {
        Some(("url", u)) if u.starts_with("https://") => Art::Url(u.into()),
        Some(("arquivo", f)) if Path::new(f).is_file() => Art::File(f.into()),
        None if cover == "bytes" => fs::read(dir.join("ultima.capa")).map_or(Art::None, |b| Art::Bytes(b.into())),
        _ => Art::None,
    };
    let (about, duration_ms) = (apps::about(id, ""), duration.parse().ok()?);
    Some(Reading { id: id.into(), launch: launch.into(), video: about.video, play: Playback {
        track: Some(Track { key: key.into(), title: title.into(), artist: artist.into(), album: album.into(), art, duration_ms }),
        position_ms: position.parse().ok()?, at: Instant::now(), app: about.name, spotify: about.spotify, ..Default::default()
    } })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("discko-som-{}", std::process::id()));
        for art in [Art::None, Art::Url("https://x/a b".into()), Art::Bytes(vec![1, 2, 3].into())] {
            let track = Track { key: "a\tb".into(), title: "Canção\nnova".into(), artist: "Fulano".into(), album: "".into(), art: art.clone(), duration_ms: 9 };
            let r = Reading { id: "Spotify.exe".into(), launch: "C:\\a b\\Spotify.exe".into(), video: false, play: Playback { track: Some(track.clone()), playing: true, ..Default::default() } };
            save(&dir, &r, 77, true).unwrap();
            let l = load(&dir).unwrap();
            assert_eq!(l.play.track.unwrap(), Track { title: "Canção nova".into(), ..track });
            assert_eq!((l.id, l.launch, l.play.position_ms, l.play.playing, l.play.app.as_str(), l.play.spotify), (r.id, r.launch, 77, false, "Spotify", true));
        }
        fs::write(dir.join("ultima.txt"), "lixo").unwrap(); assert!(load(&dir).is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
