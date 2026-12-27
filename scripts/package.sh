#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release
app="dist/Hoodie Avatar.app"
iconset=target/Hoodie.iconset
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$iconset"
for size in 16 32 128 256 512; do
 for scale in 1 2; do
  suffix=""
  if [ "$scale" = 2 ]; then suffix="@2x"; fi
  sips -Z "$((size*scale))" character/v2/idle.png --out "$iconset/icon_${size}x${size}${suffix}.png" >/dev/null
 done
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Hoodie.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Hoodie Avatar</string>
<key>CFBundleExecutable</key><string>hoodie-avatar</string>
<key>CFBundleIdentifier</key><string>local.hoodie-avatar</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>Hoodie.icns</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
cp target/release/hoodie-avatar "$app/Contents/MacOS/hoodie-avatar.new"
mv "$app/Contents/MacOS/hoodie-avatar.new" "$app/Contents/MacOS/hoodie-avatar"
codesign --force --sign - --identifier local.hoodie-avatar "$app"
codesign --verify --strict "$app"
cp target/release/hoodie-avatar dist/hoodie-avatar.new
codesign --force --sign - --identifier local.hoodie-avatar dist/hoodie-avatar.new
codesign --verify --strict dist/hoodie-avatar.new
mv dist/hoodie-avatar.new dist/hoodie-avatar
ditto -c -k --keepParent "$app" dist/Hoodie-Avatar-macOS.zip
