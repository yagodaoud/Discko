<img src="icone/discko.svg" width="112" alt="">

# Discko

[Website](https://discko.vercel.app) · [Português](README.pt-BR.md)

A cozy turntable for your second monitor. It shows what's playing on your computer, on a record player. For macOS, Windows and Linux. Native code, no Electron, light on CPU and memory.

![Discko](docs/discko.webp)

## Install

| | Download |
|---|---|
| **Windows** 10 or 11 | [Installer](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Windows-Setup.exe) · [portable zip](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Windows-Portable.zip) |
| **macOS** 14 or later, Apple Silicon or Intel | [Discko.dmg](https://github.com/yagodaoud/Discko/releases/latest/download/Discko.dmg) |
| **Linux** x86-64 | [AppImage](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Linux-x86_64.AppImage) · [.deb](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Linux-amd64.deb) · [tar.gz](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Linux-x86_64.tar.gz) |

The app isn't signed with a paid certificate, so your system will warn you the first time:

- **Windows:** click **More info**, then **Run anyway**.
- **macOS:** drag Discko to Applications and open it, then go to **System Settings → Privacy & Security** and click **Open Anyway**.
- **Linux:** make the AppImage executable (`chmod +x`). Needs Ubuntu 20.04, Debian 11 or newer.

Discko checks GitHub once a day. When there's a new version, a button shows up in the top left corner: click it and the app updates itself. The `.deb` opens the download page instead.

The app speaks English and Portuguese. It follows your system, and you can change it in Settings.

## What it does

- Follows Spotify and Spotifast on every system, plus Apple Music on the Mac, YouTube Music in the browser, and any other music app on Windows and Linux
- Play, pause, skip, seek, volume, shuffle and repeat, with your recent albums on the shelf
- Synced lyrics on the wall; click a line to jump to it
- Morning, golden hour, night, rain, snow and city scenes, or colors taken from the album cover
- Treehouse and Spaceship rooms, and a theme editor to make your own, on the Mac
- Your own lamp light, turntable color, wood and weather in the built-in scenes
- Window, full screen or a clock when the music stops
- Live wallpaper behind your desktop icons, on Mac and Windows

**Queue and search on Spotify** are optional. They need Spotify Premium and your own free Spotify app; Discko walks you through it. There's no Discko server. Lyrics come from [LRCLIB](https://lrclib.net).

## Make your own theme

![A room made with AI, before and after Discko puts the record and the covers in place](docs/themes.webp)

On the Mac, a theme is a photo plus the place of each piece. Go to **Settings → Create Theme**:

1. Paste a photo with ⌘V, or drop one in. No photo? Write an idea, then copy the prompt and the guide into your favorite AI image tool.
2. Drag the light, the record, the covers and the lyrics into place. In photos made with the prompt, the pieces are painted in bright colors, so Discko finds them for you.
3. Save it, or export a `.disckotheme` file to share. It opens with a double-click.

Themes only hold images and positions, never code. Windows and Linux can't open themes yet. The [format](docs/temas.md) is documented in Portuguese.

## Inside Spotify

Use [Spicetify](https://spicetify.app)? Discko is also an [extension](spicetify/README.md) that opens the room inside the Spotify desktop app.

## Build it yourself

```sh
git clone https://github.com/yagodaoud/Discko.git
cd Discko
```

**macOS** (Swift, in `nativo/`) needs Apple's Command Line Tools: `sh build.sh`, then `open build/Discko.app`.

**Windows and Linux** (Rust, in `pc/`) need [Rust](https://rustup.rs): `cd pc`, then `cargo run --release -p app`.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

This applies to the Windows files. We are applying for the certificate, so current releases are not signed yet.

- **Committer, reviewer and approver:** [Yago Andrade](https://github.com/yagodaoud)
- **Builds:** every file is [built on GitHub](.github/workflows/packages.yml) from this source, and every signed release is approved by hand.
- **Privacy:** read the [privacy policy](PRIVACY.md).

## Support

Discko is free. If you like it, you can buy me a coffee:

[![GitHub Sponsors](https://img.shields.io/badge/GitHub_Sponsors-EA4AAA?style=for-the-badge&logo=githubsponsors&logoColor=white)](https://github.com/sponsors/yagodaoud)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=kofi&logoColor=white)](https://ko-fi.com/yagodaoud)

- **Bitcoin:** `bc1quzsglc3w6v6sks8mtrlk2jmxk835hqmvffty7w`
- **Pix (Brazil):** `630e3820-672f-41b4-b9d3-277e46708acf`

## License

[MIT](LICENSE). Not affiliated with Spotify, Apple or Spotifast.
