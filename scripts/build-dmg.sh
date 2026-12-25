#!/bin/sh
# Builds the Mac download: the app next to a link to Applications.
# Usage: scripts/build-dmg.sh [where to put it]
set -eu
cd "$(dirname "$0")/.."
dmg=${1:-target/Lapse.dmg}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh scripts/build-mac.sh "$work/Lapse/Lapse.app"
ln -s /Applications "$work/Lapse/Applications"
hdiutil create -quiet -ov -volname Lapse -srcfolder "$work/Lapse" -format ULFO "$dmg"
echo "Built $dmg"
