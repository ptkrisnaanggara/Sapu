#!/bin/sh
# Installs Sapu on a throwaway Mac and checks how it starts. Meant for GitHub Actions: it changes the Mac it runs on.
set -eu
foto=$1
[ "${CI:-}" = true ] || { echo "Hanya untuk CI." >&2; exit 1; }
sapu=/Applications/Sapu.app/Contents/MacOS/Sapu
alat=$(mktemp -d)

cat > "$alat/jendela.swift" <<'S'
import CoreGraphics
// How many ordinary windows of Sapu are on screen.
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
print(all.filter { $0[kCGWindowOwnerName as String] as? String == "Sapu" && $0[kCGWindowLayer as String] as? Int == 0 }.count)
S
cat > "$alat/tinta.swift" <<'S'
import AppKit
// Dark pixels where menu bar icons of apps go: right of the menus, left of the clock.
let b = NSBitmapImageRep(data: try! Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))!
let k = Double(b.pixelsWide) / 1024
var n = 0
for x in Int(600 * k)..<Int(870 * k) { for y in 0..<Int(28 * k) where b.colorAt(x: x, y: y)!.brightnessComponent < 0.4 { n += 1 } }
print(Int(Double(n) / k / k))
S
cat > "$alat/login.swift" <<'S'
import AppKit
// Opens Sapu with the very event macOS sends to a login item.
let e = NSAppleEventDescriptor(eventClass: 0x61657674, eventID: 0x6f617070, targetDescriptor: nil, returnID: -1, transactionID: 0)
e.setParam(NSAppleEventDescriptor(enumCode: 0x6c676974), forKeyword: 0x70726474)
let c = NSWorkspace.OpenConfiguration()
c.appleEvent = e
c.activates = false
NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: "/Applications/Sapu.app"), configuration: c) { _, error in
    if let error { print(error); exit(1) }
    exit(0)
}
RunLoop.main.run()
S
for f in jendela tinta login; do swiftc -o "$alat/$f" "$alat/$f.swift" & done; wait

# Waits up to 30 s until `$2` prints `$3`.
tunggu() {
  for _ in $(seq 30); do
    kini=$($2 2>&1 || true)
    [ "$kini" = "$3" ] && { echo "ok: $1"; return; }
    sleep 1
  done
  screencapture -x "$foto/gagal-pasang.png"
  echo "::error::$1: '$kini', seharusnya '$3'"
  exit 1
}
jalan() { if pgrep -f "^$sapu" >/dev/null; then echo ya; else echo tidak; fi; }
login() { $sapu login; }
tinta() { screencapture -x "$alat/bar.png"; "$alat/tinta" "$alat/bar.png"; }
ikon() { if [ "$(tinta)" -gt $((kosong + 60)) ]; then echo ya; else echo tidak; fi; }
tutup() { pkill -f "^$sapu"; tunggu "Sapu berhenti" jalan tidak; tunggu "ikon hilang" ikon tidak; }

# The progress of freeing memory rests on these two: a running purge of root can be seen, and free pages can be read.
(while [ ! -e "$alat/usai" ]; do if pgrep -x purge >/dev/null; then : > "$alat/terlihat"; fi; done) & amati=$!
# It is often over too soon to be seen, which Sapu allows for.
for _ in $(seq 15); do [ -e "$alat/terlihat" ] || sudo /usr/sbin/purge; done
: > "$alat/usai"; wait $amati
[ -e "$alat/terlihat" ] || { echo "::error::purge yang berjalan tidak terlihat"; exit 1; }
vm_stat | grep -E '^Pages free: +[0-9]+\.$' || { echo "::error::vm_stat tidak terbaca"; exit 1; }
echo "ok: kemajuan pembebasan RAM dapat dibaca"

kosong=$(tinta)
sudo installer -pkg dist/Sapu-macos.pkg -target /
codesign --verify --strict /Applications/Sapu.app
tunggu "pemasang membuka Sapu" jalan ya
[ "$(stat -f %Su /Applications/Sapu.app/Contents/MacOS/Sapu)" = "$(id -un)" ] || { echo "::error::Sapu bukan milik pengguna, jadi tidak bisa memperbarui dirinya"; exit 1; }
tunggu "jendela tampil setelah dipasang" "$alat/jendela" 1
tunggu "buka saat login aktif sejak awal" login on
sleep 3; screencapture -x "$foto/pasang-1-dibuka.png"
tutup

"$alat/login"
mulai=$(date +%s)
tunggu "ikon muncul di menu bar saat login" ikon ya
echo "ikon muncul dalam $(($(date +%s) - mulai)) detik"
sleep 5; tunggu "tanpa jendela saat login" "$alat/jendela" 0
tunggu "Sapu tetap berjalan" jalan ya
screencapture -x "$foto/pasang-2-login.png"
open /Applications/Sapu.app
tunggu "dibuka lagi: jendela tampil" "$alat/jendela" 1
sleep 3; screencapture -x "$foto/pasang-3-dibuka-lagi.png"
tutup

$sapu login off
open /Applications/Sapu.app
tunggu "jendela tampil" "$alat/jendela" 1
tunggu "pilihan mati tidak ditimpa" login off
tutup
$sapu login on

# An update has another signature. Whether macOS still counts it as the same login item is worth knowing.
sudo plutil -replace CFBundleVersion -string 99 /Applications/Sapu.app/Contents/Info.plist
sudo codesign --force --sign - /Applications/Sapu.app
echo "login setelah pembaruan: $(login)"

# Removing and putting back, with a name that macOS could store in another form, and an exception.
uji="$HOME/Library/Caches/id.uji.Café & co"
mkdir -p "$uji" "$HOME/Library/Caches/id.uji.jaga"
echo satu > "$uji/a"; echo dua > "$HOME/Library/Caches/id.uji.jaga/b"
$sapu exclude add "$HOME/Library/Caches/id.uji.jaga"
# Listed with the accent as one character, on disk as a letter and a mark.
aksen="$HOME/Library/Caches/id.uji.jag"
mkdir -p "$aksen$(printf 'a\314\201')"; echo tiga > "$aksen$(printf 'a\314\201')/c"
$sapu exclude add "$aksen$(printf '\303\241')"
$sapu clean junk --yes > "$alat/bersih.txt" 2>&1 || true
tail -5 "$alat/bersih.txt"
[ ! -e "$uji" ] && [ -f "$HOME/Library/Caches/id.uji.jaga/b" ] || { echo "::error::pembersihan atau pengecualian tidak bekerja"; exit 1; }
[ -f "$aksen$(printf 'a\314\201')/c" ] || { echo "::error::pengecualian dengan huruf beraksen terbuang"; exit 1; }
echo "ok: dibuang, dan yang dikecualikan tetap ada"
$sapu history | grep "id.uji.Café"
$sapu restore --yes | tail -3
[ "$(cat "$uji/a")" = satu ] || { echo "::error::tidak kembali ke tempat asalnya"; exit 1; }
echo "ok: dikembalikan dari Tempat Sampah"
$sapu exclude remove "$HOME/Library/Caches/id.uji.jaga"
$sapu exclude remove "$aksen$(printf 'a\314\201')"
[ -z "$($sapu exclude | grep id.uji)" ] || { echo "::error::pengecualian tidak terhapus"; exit 1; }
rm -r "$uji" "$HOME/Library/Caches/id.uji.jaga" "$aksen$(printf 'a\314\201')"
# Without an iCloud account nothing qualifies, and ordinary files must be refused.
$sapu offload
echo penting > "$HOME/Documents/uji-lepas.txt"
if $sapu offload "$HOME/Documents/uji-lepas.txt"; then echo "::error::berkas di luar iCloud diterima"; exit 1; fi
[ "$(cat "$HOME/Documents/uji-lepas.txt")" = penting ]; rm "$HOME/Documents/uji-lepas.txt"
time $sapu growth --measure
$sapu self-update || true
# Depends on Homebrew's servers, so the answer is shown rather than judged.
$sapu updates | tail -5 || true

# Apps from the App Store and installer packages belong to root. Removing one has to ask for the password, and
# must leave its files alone when that is refused.
akar="/Applications/Uji Akar.app"
sisa="$HOME/Library/Caches/id.uji.akar"
sudo mkdir -p "$akar/Contents/MacOS"
sudo plutil -create xml1 "$akar/Contents/Info.plist"
sudo plutil -insert CFBundleIdentifier -string id.uji.akar "$akar/Contents/Info.plist"
sudo chown -R root:wheel "$akar"
mkdir -p "$sisa"; echo isi > "$sisa/data"
$sapu uninstall "Uji Akar" --yes > "$alat/hapus.txt" 2>&1 &
dialog() { if pgrep -x osascript >/dev/null; then echo ya; else echo tidak; fi; }
tunggu "aplikasi milik sistem meminta kata sandi" dialog ya
sleep 3; screencapture -x "$foto/hapus-kata-sandi.png"
pkill -x osascript
wait $! || true
cat "$alat/hapus.txt"
[ -d "$akar" ] && [ -f "$sisa/data" ] || { echo "::error::berkas aplikasi terbuang padahal aplikasinya tetap ada"; exit 1; }
echo "ok: aplikasi dan berkasnya tetap utuh"
# The password cannot be typed here, so the command behind the dialog is run with sudo instead.
sudo /bin/mv -n "$akar" "$HOME/.Trash/Uji Akar.app" && sudo /usr/sbin/chown -Rh "$(id -u)" "$HOME/.Trash/Uji Akar.app"
[ ! -e "$akar" ] && rm -r "$HOME/.Trash/Uji Akar.app" "$sisa"
echo "ok: dipindahkan sebagai admin, lalu bisa dihapus dari Tempat Sampah"
