//! O que se sabe de cada app pelo nome que ele usa no sistema.

#[derive(Clone, Debug, PartialEq)]
pub struct About { pub name: String, /// Navegador ou vídeo: não ganha de um app de música.
    pub video: bool, pub spotify: bool }

/// `id`: o AppUserModelID no Windows ou o nome no D-Bus no Linux. `title`: o nome que o próprio app dá, se der.
pub fn about(id: &str, title: &str) -> About {
    let low = id.split(';').next().unwrap_or(id).to_lowercase();
    let make = |name: &str, video, spotify| About { name: name.into(), video, spotify };
    // sites instalados como app, pelo Chrome e pelo Edge
    if low.contains("cinhimbnkkaeohfg") || low.starts_with("music.youtube.com") { return make("YouTube Music", false, false); }
    for (part, name) in [("spotifast", "Spotifast"), ("spotify", "Spotify")] { if low.contains(part) { return make(name, false, true); } }
    for (part, name) in [("applemusic", "Apple Music"), ("itunes", "iTunes"), ("zunemusic", "Media Player"), ("amazonmusic", "Amazon Music"), ("tidal", "TIDAL"),
        ("deezer", "Deezer"), ("foobar2000", "foobar2000"), ("musicbee", "MusicBee"), ("aimp", "AIMP"), ("winamp", "Winamp"), ("youtube-music", "YouTube Music"),
        ("pear-desktop", "YouTube Music"), ("ytmdesktop", "YouTube Music")] {
        if low.contains(part) { return make(name, false, false); }
    }
    if low.contains("zen-browser") || low == "f0dc299d809b9700" { return make("Zen", true, false); }
    for (start, name) in [("chrome", "Chrome"), ("google-chrome", "Chrome"), ("chromium", "Chromium"), ("msedge", "Edge"), ("microsoft-edge", "Edge"), ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"), ("e7cf176e110c211b", "Firefox"), ("librewolf", "LibreWolf"), ("brave", "Brave"), ("opera", "Opera"), ("vivaldi", "Vivaldi"), ("zen.", "Zen"), ("arc.", "Arc"),
        ("epiphany", "Epiphany"), ("plasma-browser-integration", "Navegador"), ("kdeconnect", "KDE Connect"), ("vlc", "VLC"), ("mpv", "mpv"), ("celluloid", "Celluloid"),
        ("totem", "Totem"), ("haruna", "Haruna"), ("microsoft.zunevideo", "Filmes e TV"), ("4df9e0f8.netflix", "Netflix")] {
        if low.starts_with(start) || format!("{low}.") == start { return make(name, true, false); }
    }
    let stem = stem(id);
    let mut name = if title.trim().is_empty() { stem.rsplit('.').next().unwrap_or(&stem).to_string() } else { title.trim().to_string() };
    if let Some(c) = name.chars().next() { name.replace_range(..c.len_utf8(), &c.to_uppercase().to_string()); }
    make(&name, false, false)
}

/// O nome mostrado é de um navegador (ou do YouTube Music): a capa que ele manda pode ser pequena ou faltar.
pub fn web(name: &str) -> bool {
    ["YouTube Music", "Zen", "Chrome", "Chromium", "Edge", "Firefox", "LibreWolf", "Brave", "Opera", "Vivaldi", "Arc", "Epiphany", "Navegador"].contains(&name)
}

/// "C:\…\Spotify.exe" → "Spotify"; "Editora.App_abc!App" → "Editora.App".
pub fn stem(id: &str) -> String {
    let s = id.split('!').next().unwrap_or(id);
    let s = s.rsplit(['\\', '/']).next().unwrap_or(s);
    let s = if id.contains('!') { s.split('_').next().unwrap_or(s) } else { s };
    match s.len().checked_sub(4) { Some(n) if s.is_char_boundary(n) && s[n..].eq_ignore_ascii_case(".exe") => s[..n].into(), _ => s.into() }
}

/// Só deixa passar um endereço `spotify:` de verdade: ele vai parar na linha de comando de outro app.
pub fn is_uri(s: &str) -> bool {
    s.len() < 300 && s.strip_prefix("spotify:").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || ":_-.%".contains(c)))
}

/// Endereço `spotify:track:…` tirado de um link ou do caminho que o Spotify usa no D-Bus.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn track_uri(s: &str) -> Option<String> {
    let id = s.strip_prefix("spotify:track:").or_else(|| s.strip_prefix("/com/spotify/track/"))
        .or_else(|| s.strip_prefix("https://open.spotify.com/").and_then(|r| r.split_once("track/")).map(|(_, id)| id))?;
    let id = id.split(['?', '/']).next()?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| format!("spotify:track:{id}"))
}

/// "Radiohead - Topic" → "Radiohead" (melhora a capa e a busca de letra).
#[cfg_attr(not(any(target_os = "windows", target_os = "linux", test)), allow(dead_code))]
pub fn clean_artist(s: &str) -> String {
    let t = s.trim();
    match t.len().checked_sub(8) {
        Some(n) if t.is_char_boundary(n) && t[n..].eq_ignore_ascii_case(" - topic") => t[..n].trim_end().into(),
        _ => t.into(),
    }
}

/// 1:1 com folga de 15%: capas de música são quadradas; miniaturas de vídeo (16:9 ou 4:3) não.
#[cfg_attr(not(any(target_os = "windows", target_os = "linux", test)), allow(dead_code))]
pub fn art_is_square(bytes: &[u8]) -> Option<bool> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
    if w == 0 || h == 0 { return None; }
    Some(w.min(h) as u64 * 100 >= w.max(h) as u64 * 85)
}

/// Decide se uma aba de navegador está tocando música (ex.: YouTube Music) e não um vídeo comum do YouTube.
#[cfg_attr(not(any(target_os = "windows", target_os = "linux", test)), allow(dead_code))]
pub fn is_browser_music(track: &base::Track, url: Option<&str>, art_square: Option<bool>, ytm_window: bool, skips: bool) -> bool {
    if track.title.trim().is_empty() { return false; }
    if let Some(u) = url.filter(|u| !u.is_empty()) {
        let low = u.to_lowercase();
        if low.contains("music.youtube.com") { return true; }
        if low.contains("youtube.com") || low.contains("youtu.be") { return false; }
    }
    if ytm_window { return true; }
    if track.artist.trim().is_empty() { return false; }
    // O YouTube Music liga "anterior" e "próxima"; um vídeo solto do YouTube não liga "anterior".
    // Vale mais que a capa: clipes no YouTube Music chegam com capa 16:9 ou sem capa nenhuma.
    if skips { return true; }
    // Sem URL (SMTC no Windows — onde o Gecko não envia AlbumTitle — e MPRIS):
    // capa 1:1 quadrada (YouTube Music envia 544x544; vídeos do YouTube enviam 16:9 ou 4:3)
    // ou álbum preenchido quando as dimensões da capa não estão disponíveis.
    match art_square {
        Some(true) => true,
        Some(false) => false,
        None => !track.album.trim().is_empty(),
    }
}

/// Pede capa maior quando o YouTube Music manda miniatura pequena (ex.: `=w60-h60-l90-rj`).
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn upgrade_art_url(u: &str) -> String {
    if !u.contains("googleusercontent.com/") { return u.into(); }
    let Some((head, tail)) = u.rsplit_once('=') else { return u.into() };
    let mut parts: Vec<&str> = tail.split('-').collect();
    let mut small = false;
    for p in &mut parts {
        if let Some(n) = p.strip_prefix('w').and_then(|s| s.parse::<u32>().ok()) && n < 500 { *p = "w544"; small = true; }
        else if let Some(n) = p.strip_prefix('h').and_then(|s| s.parse::<u32>().ok()) && n < 500 { *p = "h544"; small = true; }
        else if let Some(n) = p.strip_prefix('s').and_then(|s| s.parse::<u32>().ok()) && n < 500 { *p = "s544"; small = true; }
    }
    if small { format!("{head}={}", parts.join("-")) } else { u.into() }
}

/// A linha de `spotifast now-playing --raw`. Pelo SMTC ele não conta volume, aleatório nem repetição.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw { pub title: String, pub volume: Option<u8>, pub shuffle: Option<bool>, pub repeat: Option<base::Repeat>, pub art: Option<String> }
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn spotifast(line: &str) -> Option<Raw> {
    // state, title, artists, album, position_ms, duration_ms, volume, shuffle, repeat, art_url, saved, device
    let f: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
    if f.len() < 10 || f[1].is_empty() { return None; }
    Some(Raw {
        title: f[1].into(), volume: f[6].parse::<u8>().ok().map(|v| v.min(100)), shuffle: Some(f[7] == "on"),
        repeat: Some(match f[8] { "track" => base::Repeat::One, "context" => base::Repeat::All, _ => base::Repeat::Off }),
        art: f[9].starts_with("https://").then(|| f[9].into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for (id, name, video, spotify) in [
            ("Spotify.exe", "Spotify", false, true), ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify", false, true), ("spotifast.exe", "Spotifast", false, true),
            ("Chrome", "Chrome", true, false), ("MSEdge", "Edge", true, false), ("308046B0AF4A39CB", "Firefox", true, false), ("firefox", "Firefox", true, false),
            ("F0DC299D809B9700", "Zen", true, false), ("F0DC299D809B9700;PrivateBrowsingAUMID", "Zen", true, false), ("app.zen-browser.zen", "Zen", true, false),
            ("Chrome._crx_cinhimbnkkaeohfgghhklpkn", "YouTube Music", false, false), ("pear-desktop", "YouTube Music", false, false),
            ("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Apple Music", false, false),
            ("C:\\x\\tocador.exe", "Tocador", false, false), ("zen", "Zen", true, false), ("zenith", "Zenith", false, false),
        ] { assert_eq!(about(id, ""), About { name: name.into(), video, spotify }, "{id}"); }
        assert_eq!(about("rhythmbox", "Rhythmbox 3").name, "Rhythmbox 3");
    }
    #[test]
    fn browser_music_vs_video() {
        let song = base::Track { key: "k".into(), title: "Nude".into(), artist: "Radiohead".into(), album: "In Rainbows".into(), ..Default::default() };
        let gecko_song = base::Track { key: "g".into(), title: "Nude".into(), artist: "Radiohead".into(), album: String::new(), ..Default::default() };
        let video = base::Track { key: "v".into(), title: "Review".into(), artist: "Canal".into(), album: String::new(), ..Default::default() };
        assert!(is_browser_music(&song, None, Some(true), false, false));
        assert!(is_browser_music(&song, None, None, false, false));
        // Gecko no Windows omite AlbumTitle, mas envia capa quadrada 544x544
        assert!(is_browser_music(&gecko_song, None, Some(true), false, false));
        assert!(!is_browser_music(&song, None, Some(false), false, false)); // 16:9
        assert!(!is_browser_music(&video, None, Some(false), false, false));
        assert!(!is_browser_music(&video, None, None, false, false));
        // botões "anterior" e "próxima" ligados: YouTube Music, com qualquer capa
        assert!(is_browser_music(&video, None, Some(false), false, true));
        assert!(is_browser_music(&video, None, None, false, true));
        assert!(!is_browser_music(&video, Some("https://www.youtube.com/watch?v=abc"), None, false, true));
        // URL explícita no MPRIS ou janela ativa do YouTube Music
        assert!(is_browser_music(&video, Some("https://music.youtube.com/watch?v=abc"), Some(false), false, false));
        assert!(!is_browser_music(&song, Some("https://www.youtube.com/watch?v=abc"), Some(true), false, false));
        assert!(is_browser_music(&video, None, Some(false), true, false));
        assert_eq!(clean_artist("Radiohead - Topic"), "Radiohead");
        assert_eq!(clean_artist("Daft Punk"), "Daft Punk");
        assert_eq!(upgrade_art_url("https://lh3.googleusercontent.com/abc=w120-h120-l90-rj"), "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj");
        assert_eq!(upgrade_art_url("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"), "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj");
    }
    #[test]
    fn square_cover_check() {
        let png = |w, h| {
            let mut buf = Vec::new();
            image::RgbaImage::new(w, h).write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
            buf
        };
        assert_eq!(art_is_square(&png(544, 544)), Some(true));
        assert_eq!(art_is_square(&png(1280, 720)), Some(false));
        assert_eq!(art_is_square(&png(480, 360)), Some(false));
    }
    #[test]
    fn uris() {
        assert!(is_uri("spotify:playlist:37i9dQZF1EYkqdzj48dyYq"));
        for bad in ["", "spotify:", "http://x", "spotify:a b", "spotify:track:x\" --y", "spotify:a&calc"] { assert!(!is_uri(bad), "{bad}"); }
        for s in ["spotify:track:4uLU6h", "/com/spotify/track/4uLU6h", "https://open.spotify.com/track/4uLU6h?si=1", "https://open.spotify.com/intl-pt/track/4uLU6h"] { assert_eq!(track_uri(s).as_deref(), Some("spotify:track:4uLU6h")); }
        assert_eq!(track_uri("https://open.spotify.com/episode/4uLU6h"), None);
    }
    #[test]
    fn spotifast_line() {
        let r = spotifast("playing\tNome\tFulano\tDisco\t1000\t200000\t37\ton\tcontext\thttps://i.scdn.co/image/a\tyes\tPC\n").unwrap();
        assert_eq!(r, Raw { title: "Nome".into(), volume: Some(37), shuffle: Some(true), repeat: Some(base::Repeat::All), art: Some("https://i.scdn.co/image/a".into()) });
        assert_eq!(spotifast("nothing"), None);
    }
}
