#!/bin/sh
# Builds the app for local testing. Ad-hoc signed, so not for distribution.
# Usage: scripts/build-mac.sh [where to put it]
set -eu
cd "$(dirname "$0")/.."
app=${1:-target/Lapse.app}
version=$(plutil -extract version raw apps/desktop/src-tauri/tauri.conf.json)
npm --prefix apps/desktop run build
cargo build --release --locked -p lapse-agent -p lapse-window

why="Lapse looks for new files here so it can ask how long to keep them."

# bundle <app> <name> <program> <identifier> <extra Info.plist keys>
bundle() {
  mkdir -p "$1/Contents/MacOS" "$1/Contents/Resources"
  cp "${CARGO_TARGET_DIR:-target}/release/$3" "$1/Contents/MacOS/"
  cp brand/app-icon/Lapse.icns "$1/Contents/Resources/"
  cat > "$1/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>$4</string>
  <key>CFBundleName</key><string>$2</string>
  <key>CFBundleExecutable</key><string>$3</string>
  <key>CFBundleIconFile</key><string>Lapse</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSDownloadsFolderUsageDescription</key><string>$why</string>
  <key>NSDesktopFolderUsageDescription</key><string>$why</string>
  <key>NSDocumentsFolderUsageDescription</key><string>$why</string>
  $5
</dict></plist>
PLIST
}

rm -rf "$app"
# The part that macOS starts is an app of its own, so opening Lapse never lands in a running popup.
agent="$app/Contents/Helpers/Lapse Agent.app"
bundle "$agent" Lapse lapse-agent dev.lapse.agent "<key>LSUIElement</key><true/>"
bundle "$app" Lapse lapse-window dev.lapse.app ""
codesign --force --sign - "$agent"
codesign --force --sign - "$app"
echo "Built $app"
