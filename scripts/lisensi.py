#!/usr/bin/env python3
"""Writes PIHAK-KETIGA.txt (every licence text shipped with Sapu) and crates/app/assets/pustaka.txt (the list
shown in the app). Run after changing dependencies; CI fails when the result differs from what is committed."""
import json, re, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
LICENCE = re.compile(r"(licen[sc]e|copying|notice|copyright|unlicense|^ofl|^ufl)", re.I)


def cargo(*args):
    return subprocess.run(["cargo", *args, "--locked"], cwd=ROOT, check=True, capture_output=True, text=True).stdout


shipped = set()
for target in TARGETS:
    for line in cargo("tree", "-p", "sapu", "--target", target, "-e", "normal", "--prefix", "none", "-f", "{p}").splitlines():
        name, version = line.split()[:2]
        shipped.add((name, version.lstrip("v")))

packages = [p for p in json.loads(cargo("metadata", "--format-version", "1"))["packages"] if p["source"] and (p["name"], p["version"]) in shipped]
packages.sort(key=lambda p: (p["name"].lower(), p["version"]))

texts = {}  # licence text -> packages using it
for p in packages:
    folder = Path(p["manifest_path"]).parent
    for f in sorted(folder.rglob("*")):
        if f.is_file() and LICENCE.search(f.name) and f.suffix.lower() in ("", ".txt", ".md", ".mit", ".apache") and f.stat().st_size < 60_000:
            text = "\n".join(l.rstrip() for l in f.read_text("utf-8", "replace").splitlines()).strip()
            users = texts.setdefault(text, [])
            label = f"{p['name']} {p['version']}"
            if text and label not in users:
                users.append(label)
texts.pop("", None)

rows = [f"{p['name']} {p['version']}\t{(p['license'] or 'lihat berkas lisensi').replace('/', ' OR ').replace('  ', ' ')}" for p in packages]
(ROOT / "crates/app/assets/pustaka.txt").write_text("\n".join(rows) + "\n")

line = "=" * 80
out = ["Sapu memuat karya pihak ketiga berikut. / Sapu includes the following third-party work.", "",
       "Font Inter\tOFL-1.1", *rows]
inter = (ROOT / "crates/app/assets/Inter-LICENSE.txt").read_text().strip()
for text, users in [(inter, ["Font Inter"]), *texts.items()]:
    out += ["", line, ", ".join(users), line, "", text]
have = {u for users in texts.values() for u in users}
bare = [p for p in packages if f"{p['name']} {p['version']}" not in have]
assert all("MIT" in p["license"] for p in bare), "a package without a licence file is not under MIT"
out += ["", line, "Published without a licence file; used under the MIT License", line, ""]
out += [f"{p['name']} {p['version']}: {', '.join(p['authors']) or 'its contributors'} ({p['repository'] or 'crates.io'})" for p in bare]
own = (ROOT / "LICENSE").read_text()
out += ["", own[own.index("Permission is hereby"):].strip()]
(ROOT / "PIHAK-KETIGA.txt").write_text("\n".join(out) + "\n")
print(len(packages), "pustaka,", len(texts), "teks lisensi,", len(bare), "tanpa berkas lisensi")
