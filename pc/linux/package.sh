#!/bin/sh
# Builds and assembles the AppImage, .deb and .tar.gz in target/packages.
# With cargo-zigbuild and zig on the PATH, the binary works from Ubuntu 20.04 up; without them, only on systems like yours.
# The AppImage needs appimagetool on the PATH.
set -e
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); T=x86_64-unknown-linux-gnu; O=$PWD/target/packages; mkdir -p "$O"
# keeps the builder's folder name out of the executable
export RUSTFLAGS="--remap-path-prefix=$HOME=. --remap-path-prefix=$PWD=discko"
if command -v cargo-zigbuild >/dev/null && command -v zig >/dev/null; then cargo zigbuild --release -p app --target $T.2.31; else cargo build --release -p app --target $T; fi
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
assemble() { # $1: folder that plays the part of /usr
  install -Dm755 target/$T/release/discko "$1/bin/discko"
  install -Dm644 linux/discko.desktop "$1/share/applications/discko.desktop"
  install -Dm644 linux/discko.xml "$1/share/mime/packages/discko.xml"
  install -Dm644 app/resources/discko.png "$1/share/icons/hicolor/256x256/apps/discko.png"
}

D=$W/discko-$V; assemble "$D"; cp ../LICENSE "$D/"
tar -C "$W" --owner=0 --group=0 -czf "$O/Discko-Linux-x86_64.tar.gz" "discko-$V"

D=$W/deb; assemble "$D/usr"; install -Dm644 ../LICENSE "$D/usr/share/doc/discko/copyright"; mkdir "$D/DEBIAN"
cat > "$D/DEBIAN/control" <<F
Package: discko
Version: $V
Architecture: amd64
Maintainer: Discko <noreply@github.com>
Installed-Size: $(du -sk "$D/usr" | cut -f1)
Depends: libc6 (>= 2.31), libgl1, libegl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6
Recommends: gnome-keyring | kwalletmanager
Section: sound
Priority: optional
Homepage: https://github.com/yagodaoud/Discko
Description: A cozy turntable for your second monitor
 Shows what is playing on Spotify or any other music app, on a record player.
F
cat > "$D/DEBIAN/postinst" <<'P'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then update-mime-database /usr/share/mime >/dev/null 2>&1 || true; fi
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database /usr/share/applications >/dev/null 2>&1 || true; fi
P
cat > "$D/DEBIAN/postrm" <<'P'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then update-mime-database /usr/share/mime >/dev/null 2>&1 || true; fi
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database /usr/share/applications >/dev/null 2>&1 || true; fi
P
chmod 755 "$D/DEBIAN/postinst" "$D/DEBIAN/postrm"
chmod -R u=rwX,go=rX "$D"; dpkg-deb --root-owner-group -Zxz --build "$D" "$O/Discko-Linux-amd64.deb" >/dev/null

if command -v appimagetool >/dev/null; then
  D=$W/Discko.AppDir; assemble "$D/usr"; cp linux/discko.desktop app/resources/discko.png "$D/"; ln -s discko.png "$D/.DirIcon"; ln -s usr/bin/discko "$D/AppRun"
  ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 appimagetool -n "$D" "$O/Discko-Linux-x86_64.AppImage" >/dev/null 2>&1
fi
ls -la "$O"
