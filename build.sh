#!/bin/sh
# Compila e monta build/Discko.app
set -e
cd "$(dirname "$0")"
A=build/Discko.app/Contents
rm -rf build/Discko.app; mkdir -p $A/MacOS $A/Resources
# um executável só, para os Macs com chip Apple e com Intel
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
for c in arm64 x86_64; do swiftc -O -swift-version 5 -module-name Discko -target $c-apple-macos14.0 nativo/*.swift -o "$T/$c"; done
lipo -create "$T/arm64" "$T/x86_64" -output $A/MacOS/Discko
clang -O2 -dynamiclib -fobjc-arc -arch arm64 -arch x86_64 -mmacosx-version-min=14.0 -framework Foundation -framework ImageIO nativo/NowPlaying.m -o $A/Resources/NowPlaying.dylib
cp -R nativo/img nativo/temas $A/Resources/; cp icone/Discko.icns $A/Resources/
cat > $A/Info.plist <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.discko.app</string>
<key>CFBundleName</key><string>Discko</string>
<key>CFBundleExecutable</key><string>Discko</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.1.1</string>
<key>CFBundleVersion</key><string>6</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>CFBundleLocalizations</key><array><string>en</string><string>pt-BR</string></array>
<key>CFBundleIconFile</key><string>Discko</string>
<key>CFBundleDocumentTypes</key><array><dict><key>CFBundleTypeName</key><string>Discko Theme</string><key>CFBundleTypeRole</key><string>Editor</string><key>LSHandlerRank</key><string>Owner</string><key>LSItemContentTypes</key><array><string>app.discko.theme</string></array></dict></array>
<key>UTExportedTypeDeclarations</key><array><dict><key>UTTypeIdentifier</key><string>app.discko.theme</string><key>UTTypeDescription</key><string>Discko Theme</string><key>UTTypeConformsTo</key><array><string>public.data</string></array><key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>disckotheme</string></array></dict></dict></array>
<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
<key>NSAppleEventsUsageDescription</key><string>To show the song playing in Spotify or Music and control play, pause and track.</string>
</dict></plist>
P
# o pedido de permissão do macOS sai no idioma do sistema
mkdir -p $A/Resources/en.lproj $A/Resources/pt-BR.lproj
echo '"NSAppleEventsUsageDescription" = "To show the song playing in Spotify or Music and control play, pause and track.";' > $A/Resources/en.lproj/InfoPlist.strings
echo '"NSAppleEventsUsageDescription" = "Para mostrar a música que está tocando no Spotify ou no Música e controlar play, pausa e faixa.";' > $A/Resources/pt-BR.lproj/InfoPlist.strings
codesign --force --sign - build/Discko.app
echo "Pronto: $PWD/build/Discko.app"
