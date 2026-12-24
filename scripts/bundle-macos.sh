#!/bin/sh
# Builds dist/Sapu.app. Run on a Mac with Rust and the Xcode Command Line Tools installed.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || { echo "Jalankan skrip ini di macOS." >&2; exit 1; }
cargo build --release -p sapu
app=dist/Sapu.app
mkdir -p "$app/Contents/MacOS"
cp target/release/sapu "$app/Contents/MacOS/Sapu"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>id.sapu.app</string>
  <key>CFBundleName</key><string>Sapu</string>
  <key>CFBundleExecutable</key><string>Sapu</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
# Ad-hoc signature: enough for this Mac. Distribution needs a Developer ID and notarization.
codesign --force --sign - "$app"
echo "Selesai: $app"
