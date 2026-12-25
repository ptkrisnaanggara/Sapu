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
swiftc -o "$alat/jendela" "$alat/jendela.swift" & swiftc -o "$alat/login" "$alat/login.swift"; wait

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
tutup() { pkill -f "^$sapu"; tunggu "Sapu berhenti" jalan tidak; }

sudo installer -pkg dist/Sapu-macos.pkg -target /
codesign --verify --strict /Applications/Sapu.app
tunggu "pemasang membuka Sapu" jalan ya
tunggu "jendela tampil setelah dipasang" "$alat/jendela" 1
tunggu "buka saat login aktif sejak awal" login on
sleep 3; screencapture -x "$foto/pasang-1-dibuka.png"
tutup

"$alat/login"
tunggu "Sapu mulai saat login" jalan ya
sleep 6; tunggu "tanpa jendela saat login" "$alat/jendela" 0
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
