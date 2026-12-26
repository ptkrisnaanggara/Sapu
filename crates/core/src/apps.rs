use crate::lang::t;
use crate::fsutil::{children, ext, name, size_of};
use crate::{Env, Group, Progress, Safety};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Serialize)]
pub struct App {
    pub name: String,
    pub id: String,
    pub version: String,
    pub build: String,
    pub path: PathBuf,
    pub size: u64,
    pub feed: Option<String>,
    /// Key its updates are signed with (`SUPublicEDKey`).
    pub key: Option<String>,
}

pub fn read_app(path: &Path) -> Option<App> {
    let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let d = info.as_dictionary()?;
    let s = |k: &str| d.get(k).and_then(|v| v.as_string()).unwrap_or_default().to_owned();
    Some(App {
        name: path.file_stem()?.to_string_lossy().into_owned(),
        id: s("CFBundleIdentifier"),
        version: s("CFBundleShortVersionString"),
        build: s("CFBundleVersion"),
        path: path.to_owned(),
        size: 0,
        feed: Some(s("SUFeedURL")).filter(|f| f.starts_with("https://")),
        key: Some(s("SUPublicEDKey")).filter(|k| !k.is_empty()),
    })
}

/// The app's icon as width, height and RGBA pixels. Reads the PNG images that `.icns` files have held
/// since macOS 10.7; apps that keep their icon only in an asset catalogue give `None`.
pub fn icon(app: &App) -> Option<(u32, u32, Vec<u8>)> {
    let info = plist::Value::from_file(app.path.join("Contents/Info.plist")).ok()?;
    let file = Path::new(info.as_dictionary()?.get("CFBundleIconFile")?.as_string()?).file_name()?.to_owned();
    let path = app.path.join("Contents/Resources").join(file).with_extension("icns");
    if path.metadata().ok()?.len() > 20_000_000 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let mut rest = data.strip_prefix(b"icns")?.get(4..)?;
    let mut best: Option<(usize, &[u8])> = None;
    while let Some((head, _)) = rest.split_first_chunk::<8>() {
        let len = u32::from_be_bytes(head[4..].try_into().unwrap()) as usize;
        let body = rest.get(8..len)?;
        // 128 pixels is ideal here; larger ones cost more to decode.
        let rank = [&b"ic07"[..], b"ic12", b"ic13", b"ic08", b"ic14", b"ic09", b"ic10"].iter().position(|k| *k == &head[..4]);
        if let Some(r) = rank && body.starts_with(b"\x89PNG") && best.is_none_or(|b| r < b.0) {
            best = Some((r, body));
        }
        rest = &rest[len..];
    }
    let img = image::load_from_memory_with_format(best?.1, image::ImageFormat::Png).ok()?.thumbnail(128, 128).into_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// Every installed app, Apple's included; vendors sometimes nest them one folder deep.
fn installed(env: &Env) -> Vec<App> {
    let mut out = vec![];
    for dir in [env.sys("/Applications"), env.sys("/System/Applications"), env.home.join("Applications")] {
        for e in children(&dir) {
            if ext(&e) == "app" {
                out.extend(read_app(&e));
            } else if e.is_dir() {
                out.extend(children(&e).iter().filter(|x| ext(x) == "app").filter_map(|x| read_app(x)));
            }
        }
    }
    out
}

fn is_apple(id: &str) -> bool {
    id.to_lowercase().starts_with("com.apple.")
}

/// Third-party apps with sizes, largest first.
pub fn list(env: &Env, p: &Progress) -> Vec<App> {
    p.set_stage(t("Membaca aplikasi", "Reading apps"));
    let mut v: Vec<App> = installed(env)
        .into_par_iter()
        .filter(|a| !is_apple(&a.id))
        .map(|mut a| {
            a.size = size_of(&a.path, p);
            a
        })
        .collect();
    v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    v
}

const SUPPORT: &[&str] = &[
    "Application Support", "Caches", "Containers", "HTTPStorages", "LaunchAgents", "Logs", "Preferences",
    "Saved Application State", "WebKit", "Application Scripts",
];

/// The bundle id a support file is named after, without its file extension.
fn stem(n: &str) -> &str {
    [".savedState", ".plist", ".binarycookies"].iter().find_map(|s| n.strip_suffix(s)).unwrap_or(n)
}

/// `name` is the id itself or something scoped below it (`com.foo.app.helper`).
pub(crate) fn belongs(n: &str, id: &str) -> bool {
    let (n, id) = (stem(n).to_lowercase(), id.to_lowercase());
    n == id || id.split('.').count() >= 3 && n.strip_prefix(&id).is_some_and(|r| r.starts_with('.'))
}

/// The app bundle plus the files it left around the Library.
pub fn uninstall_plan(env: &Env, app: &App, p: &Progress) -> Vec<Group> {
    p.set_stage(&app.name);
    let others: Vec<App> = installed(env).into_iter().filter(|a| a.path != app.path).collect();
    let mut bundle = Group::new(t("Aplikasi", "Application"), "", Safety::Safe);
    // An app that stays must not lose its settings.
    bundle.leads = true;
    bundle.push(app.path.clone(), size_of(&app.path, p), app.version.clone());

    let mut files = Group::new(t("Berkas terkait", "Related files"), t("Cocok persis dengan identitas aplikasi.", "Exact match with the app's identity."), Safety::Safe);
    let mut maybe = Group::new(t("Mungkin terkait", "Possibly related"), t("Dicocokkan lewat nama atau dipakai bersama; periksa dahulu.", "Matched by name or shared with others; check first."), Safety::Review);
    // A second copy or an unidentifiable app makes ownership ambiguous: remove the bundle only.
    let unique = !app.id.is_empty() && !others.iter().any(|a| a.id.eq_ignore_ascii_case(&app.id));
    if unique && !is_apple(&app.id) {
        for dir in SUPPORT {
            for f in children(&env.lib(dir)) {
                let n = name(&f);
                let claimed = others.iter().any(|o| o.id.len() > app.id.len() && belongs(&n, &o.id));
                if belongs(&n, &app.id) && !claimed {
                    let size = size_of(&f, p);
                    files.push(f, size, *dir);
                } else if n == app.name && ["Application Support", "Caches", "Logs"].contains(dir) {
                    let size = size_of(&f, p);
                    maybe.push(f, size, *dir);
                }
            }
        }
        for f in children(&env.lib("Group Containers")) {
            // Named TEAMID.id or group.id
            if name(&f).split_once('.').is_some_and(|(_, rest)| rest.eq_ignore_ascii_case(&app.id)) {
                let size = size_of(&f, p);
                maybe.push(f, size, "Group Containers");
            }
        }
    }
    [bundle, files, maybe].into_iter().filter(|g| !g.items.is_empty()).collect()
}

/// Files named after a bundle id whose vendor has no app installed any more.
pub fn leftovers(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Sisa aplikasi", "App leftovers"));
    let vendor = |id: &str| id.to_lowercase().split('.').take(2).collect::<Vec<_>>().join(".");
    let vendors: std::collections::HashSet<_> = installed(env).iter().map(|a| vendor(&a.id)).collect();
    let mut found: std::collections::BTreeMap<String, Group> = Default::default();
    for dir in SUPPORT {
        for f in children(&env.lib(dir)) {
            let n = name(&f);
            let id = stem(&n);
            let parts: Vec<_> = id.split('.').collect();
            let reverse_dns = parts.len() >= 3
                && ["com", "org", "net", "io", "co", "de", "app", "dev", "me", "ai"].contains(&parts[0])
                && parts.iter().all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            if !reverse_dns || is_apple(id) || vendors.contains(&vendor(id)) {
                continue;
            }
            let key = parts[..3].join(".");
            let size = size_of(&f, p);
            found
                .entry(key.to_lowercase())
                .or_insert_with(|| Group::new(key, t("Tidak ada aplikasi dari pembuat ini yang ditemukan. Alat baris perintah bisa saja masih memakainya.", "No app from this developer was found. A command-line tool may still use it."), Safety::Review))
                .push(f, size, *dir);
        }
    }
    let mut v: Vec<_> = found.into_values().collect();
    v.sort_by_key(|g| std::cmp::Reverse(g.total()));
    v
}

#[derive(Clone, Debug, Serialize)]
pub struct Update {
    pub app: App,
    pub latest: String,
    pub build: String,
    pub url: String,
    pub signature: String,
    /// Why Sapu cannot install it itself; the app's own updater still can.
    pub blocked: Option<String>,
}

/// Compares dotted versions numerically: 1.10 is newer than 1.9.
pub fn newer(candidate: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse().unwrap_or(0)).collect()
    };
    let (mut a, mut b) = (parse(candidate), parse(current));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b
}

/// One release from a Sparkle feed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub build: String,
    pub version: String,
    pub url: String,
    pub signature: String,
}

/// Newest stable release in an appcast that runs on this macOS version.
pub fn parse_appcast(xml: &str, os: &str) -> Option<Release> {
    const NS: &str = "http://www.andymatuschak.org/xml-namespaces/sparkle";
    let doc = roxmltree::Document::parse(xml).ok()?;
    let mut best: Option<Release> = None;
    for item in doc.descendants().filter(|n| n.has_tag_name("item")) {
        let child = |t: &str| item.children().find(|c| c.has_tag_name((NS, t))).and_then(|c| c.text()).map(|s| s.trim().to_owned());
        let enclosure = item.children().find(|c| c.has_tag_name("enclosure"));
        let attr = |t: &str| enclosure.and_then(|e| e.attribute((NS, t))).map(str::to_owned);
        let get = |t: &str| child(t).or_else(|| attr(t));
        let unsuitable = child("channel").is_some() // beta or other opt-in channel
            || attr("os").is_some_and(|o| o != "macos")
            || child("minimumSystemVersion").is_some_and(|min| newer(&min, os))
            || child("maximumSystemVersion").is_some_and(|max| newer(os, &max))
            || child("hardwareRequirements").is_some_and(|h| h.contains("arm64")) && !cfg!(target_arch = "aarch64");
        let Some(build) = get("version").filter(|_| !unsuitable) else { continue };
        if best.as_ref().is_none_or(|b| newer(&build, &b.build)) {
            best = Some(Release {
                version: get("shortVersionString").unwrap_or_else(|| build.clone()),
                url: enclosure.and_then(|e| e.attribute("url")).unwrap_or_default().to_owned(),
                signature: attr("edSignature").unwrap_or_default(),
                build,
            });
        }
    }
    best
}

/// Pairs an app with a release if that is newer, noting what prevents installing it from here.
pub fn update_for(app: &App, r: Release) -> Option<Update> {
    if !newer(&r.build, &app.build) {
        return None;
    }
    let blocked = if app.key.is_none() || r.signature.is_empty() {
        Some(t("tidak bertanda tangan Ed25519; perbarui dari dalam aplikasinya", "not signed with Ed25519; update from within the app"))
    } else if !r.url.starts_with("https://") {
        Some(t("alamat unduhan tidak aman; perbarui dari dalam aplikasinya", "the download address is not secure; update from within the app"))
    } else if !["zip", "dmg"].contains(&crate::install::archive_kind(&r.url).as_str()) {
        Some(t("format pembaruan belum didukung; perbarui dari dalam aplikasinya", "update format not supported yet; update from within the app"))
    } else {
        None
    };
    Some(Update { app: app.clone(), latest: r.version, build: r.build, url: r.url, signature: r.signature, blocked: blocked.map(str::to_owned) })
}

/// Asks each app's own Sparkle feed for a newer version. Contacts the vendors' servers. Fails if none of
/// them answers, which must not look like everything being up to date.
pub fn updates(apps: &[App], p: &Progress) -> Result<Vec<Update>, String> {
    p.set_stage(t("Memeriksa pembaruan", "Checking for updates"));
    let os = sysinfo::System::os_version().unwrap_or_default();
    let answered = std::sync::atomic::AtomicBool::new(false);
    let found = apps.par_iter()
        .filter(|_| !p.cancelled())
        .filter_map(|app| {
            let out = Command::new("/usr/bin/curl")
                .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "15", "--max-filesize", "10000000", "--"])
                .arg(app.feed.as_ref()?)
                .output()
                .ok()?;
            p.tick();
            if out.status.success() {
                answered.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            update_for(app, parse_appcast(std::str::from_utf8(&out.stdout).ok()?, &os)?)
        })
        .collect();
    if answered.into_inner() || p.cancelled() || apps.iter().all(|a| a.feed.is_none()) {
        Ok(found)
    } else {
        Err(t("Tidak ada server pembaruan yang menjawab. Periksa sambungan internet Anda.", "No update server answered. Check your internet connection.").into())
    }
}
