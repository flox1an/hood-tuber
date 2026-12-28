#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release
VERSION=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')
app="dist/HoodTuber.app"
resources="$app/Contents/Resources"
iconset=target/HoodTuber.iconset
mkdir -p "$app/Contents/MacOS" "$resources" "$iconset"
for size in 16 32 128 256 512; do
 for scale in 1 2; do
  suffix=""
  if [ "$scale" = 2 ]; then suffix="@2x"; fi
  sips -Z "$((size*scale))" assets/icon.png --out "$iconset/icon_${size}x${size}${suffix}.png" >/dev/null
 done
done
iconutil -c icns "$iconset" -o "$resources/HoodTuber.icns"

# Characters are data: every folder in character/ ships, work material does not.
ship_characters() {
 rm -rf "$1"
 mkdir -p "$1"
 rsync -a --exclude plates --exclude '.*' character/ "$1/"
}
ship_characters "$resources/characters"
ship_characters dist/characters

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>HoodTuber</string>
<key>CFBundleExecutable</key><string>hoodtuber</string>
<key>CFBundleIdentifier</key><string>local.hoodtuber</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>HoodTuber.icns</string>
<key>CFBundleVersion</key><string>${VERSION}</string>
<key>CFBundleShortVersionString</key><string>${VERSION}</string>
<key>NSMicrophoneUsageDescription</key><string>Only used to shape the mouth of your avatar while you speak.</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
cp target/release/hoodtuber "$app/Contents/MacOS/hoodtuber.new"
mv "$app/Contents/MacOS/hoodtuber.new" "$app/Contents/MacOS/hoodtuber"
codesign --force --sign - --identifier local.hoodtuber "$app"
codesign --verify --strict "$app"
cp target/release/hoodtuber dist/hoodtuber.new
codesign --force --sign - --identifier local.hoodtuber dist/hoodtuber.new
codesign --verify --strict dist/hoodtuber.new
mv dist/hoodtuber.new dist/hoodtuber
ditto -c -k --keepParent "$app" dist/HoodTuber-macOS.zip
