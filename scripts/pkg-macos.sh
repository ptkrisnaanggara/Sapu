#!/bin/sh
# Turns dist/Sapu.app, built by bundle-macos.sh, into the installer dist/Sapu-macos.pkg.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || { echo "Jalankan skrip ini di macOS." >&2; exit 1; }
[ -d dist/Sapu.app ] || { echo "Jalankan scripts/bundle-macos.sh dulu." >&2; exit 1; }
version=$(plutil -extract CFBundleShortVersionString raw dist/Sapu.app/Contents/Info.plist)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/akar"
ditto dist/Sapu.app "$work/akar/Sapu.app"
pkgbuild --analyze --root "$work/akar" "$work/komponen.plist"
# Otherwise macOS would update a copy it finds elsewhere, such as in Downloads, instead of installing to Applications.
plutil -replace 0.BundleIsRelocatable -bool NO "$work/komponen.plist"
pkgbuild --root "$work/akar" --component-plist "$work/komponen.plist" --install-location /Applications \
  --identifier id.sapu.app.pkg --version "$version" --scripts scripts/pkg/skrip "$work/Sapu.pkg"
sed "s/VERSI/$version/" scripts/pkg/distribusi.xml > "$work/distribusi.xml"
productbuild --distribution "$work/distribusi.xml" --resources scripts/pkg/isi --package-path "$work" dist/Sapu-macos.pkg
echo "Selesai: dist/Sapu-macos.pkg"
