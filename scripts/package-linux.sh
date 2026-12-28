#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo build --release

DIST="$ROOT/dist/HoodTuber-Linux"
rm -rf "$DIST"
mkdir -p "$DIST"

cp "$ROOT/target/release/hoodtuber" "$DIST/hoodtuber"
rsync -a --exclude plates --exclude '.*' "$ROOT/character/" "$DIST/characters/"
cp "$ROOT/assets/icon.png" "$DIST/icon.png"
cp "$ROOT/README.md" "$DIST/README.md"

cat > "$DIST/hoodtuber.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=HoodTuber
Comment=2D VTuber studio for OBS
Exec=hoodtuber
Icon=hoodtuber
Categories=AudioVideo;Video;
Terminal=false
EOF

ARCHIVE="$ROOT/dist/HoodTuber-Linux.tar.gz"
rm -f "$ARCHIVE"
tar -C "$ROOT/dist" -czf "$ARCHIVE" "HoodTuber-Linux"

echo "Built $DIST and $ARCHIVE"
