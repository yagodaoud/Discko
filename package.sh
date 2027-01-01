#!/bin/sh
# Builds and assembles build/Discko.dmg, ready for the Releases page
set -e
cd "$(dirname "$0")"
sh build.sh
P=$(mktemp -d); trap 'rm -rf "$P"' EXIT
cp -R build/Discko.app "$P/"; ln -s /Applications "$P/Applications"
hdiutil create -quiet -ov -volname Discko -srcfolder "$P" -format UDZO build/Discko.dmg
echo "Done: $PWD/build/Discko.dmg"
