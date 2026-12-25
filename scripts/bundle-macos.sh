#!/bin/sh
# Builds dist/Sapu.app for this Mac, or for both Apple Silicon and Intel with SAPU_UNIVERSAL=1. Run on a Mac with Rust and the Xcode Command Line Tools installed.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || { echo "Jalankan skrip ini di macOS." >&2; exit 1; }
app=dist/Sapu.app
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp LICENSE PIHAK-KETIGA.txt crates/app/assets/Inter-LICENSE.txt crates/app/assets/Sapu.icns "$app/Contents/Resources/"
if [ "${SAPU_UNIVERSAL:-}" = 1 ]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo build --release -p sapu --target aarch64-apple-darwin --target x86_64-apple-darwin
  lipo -create -output "$app/Contents/MacOS/Sapu" \
    target/aarch64-apple-darwin/release/sapu target/x86_64-apple-darwin/release/sapu
else
  cargo build --release -p sapu
  cp target/release/sapu "$app/Contents/MacOS/Sapu"
fi
cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>id.sapu.app</string>
  <key>CFBundleName</key><string>Sapu</string>
  <key>CFBundleExecutable</key><string>Sapu</string>
  <key>CFBundleIconFile</key><string>Sapu</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleLocalizations</key><array><string>en</string><string>id</string></array>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHumanReadableCopyright</key><string>© 2026 Krisna Anggara. MIT License.</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
# Ad-hoc signature: enough for this Mac. Distribution needs a Developer ID and notarization.
codesign --force --sign - "$app"
echo "Selesai: $app"
