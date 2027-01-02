use sapu_core::*;
use std::fs;
use std::path::Path;

#[path = "../examples/fake_mac.rs"]
#[allow(dead_code)]
mod fake;

struct Mac {
    env: Env,
    p: Progress,
    _dir: tempfile::TempDir,
}

fn mac() -> Mac {
    let dir = tempfile::tempdir().unwrap();
    fake::build(dir.path());
    Mac { env: Env::fake(dir.path().canonicalize().unwrap()), p: Progress::default(), _dir: dir }
}

impl Mac {
    fn home(&self, rel: &str) -> std::path::PathBuf {
        self.env.home.join(rel)
    }
}

fn labels(gs: &[Group]) -> Vec<&str> {
    gs.iter().flat_map(|g| &g.items).map(|i| i.label.as_str()).collect()
}

fn group<'a>(gs: &'a [Group], title: &str) -> &'a Group {
    gs.iter().find(|g| g.title == title).unwrap_or_else(|| panic!("tidak ada grup {title}"))
}

fn select_all(gs: &mut [Group]) {
    gs.iter_mut().flat_map(|g| &mut g.items).for_each(|i| i.selected = true);
}

#[test]
fn junk_scan_then_clean_moves_only_safe_items_to_trash() {
    let m = mac();
    let gs = junk::scan(&m.env, &m.p);
    let caches = labels(std::slice::from_ref(group(&gs, "Cache aplikasi"))).join(" ");
    assert!(caches.contains("com.contoh.lukisan") && !caches.contains("com.apple"));
    assert_eq!(labels(std::slice::from_ref(group(&gs, "Item login rusak"))), ["com.hilang.helper.plist"]);
    assert_eq!(labels(std::slice::from_ref(group(&gs, "Preferensi rusak"))), ["com.contoh.rusak.plist"]);
    assert!(group(&gs, "Cadangan perangkat iOS").items.iter().all(|i| !i.selected));

    let r = clean::clean(&m.env, &gs, &m.p);
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(r.trashed && r.bytes > 20_000_000);
    assert!(!m.home("Library/Caches/com.contoh.lukisan").exists());
    assert!(m.home(".Trash/com.contoh.lukisan/thumbs.db").exists());
    assert!(m.home("Library/Application Support/MobileSync/Backup/0000-AAAA").exists());
    assert!(m.home("Library/Caches/com.apple.Safari").exists());
    assert!(m.home("Library/Logs/Sapu/history.log").exists());
}

#[test]
fn every_scanner_result_passes_the_safety_gate() {
    let m = mac();
    let mut all = junk::scan(&m.env, &m.p);
    all.extend(junk::ai(&m.env, &m.p));
    all.extend(junk::mail(&m.env, &m.p));
    all.extend(junk::trash_bin(&m.env, &m.p));
    all.extend(clutter::large_and_old(&m.env, &m.p));
    all.extend(clutter::duplicates(&m.env, &m.p));
    all.extend(clutter::similar_images(&m.env, &m.p));
    all.extend(clutter::downloads(&m.env, &m.p));
    all.extend(privacy::scan(&m.env, &m.p));
    all.extend(apps::leftovers(&m.env, &m.p));
    all.extend(protection::scan(&m.env, &m.p));
    for g in all.iter().filter(|g| g.removal != Removal::ReadOnly && g.removal != Removal::Admin) {
        for i in &g.items {
            safety::check(&m.env, &i.path).unwrap_or_else(|e| panic!("{}: {e}", i.path.display()));
        }
    }
}

#[test]
fn safety_gate_refuses_dangerous_paths() {
    use safety::Refusal::*;
    let m = mac();
    let check = |p: &Path| safety::check(&m.env, p).unwrap_err();
    for keep in ["", "Library", "library/caches", "Documents", "Library/Keychains/login.keychain-db",
        "Library/CloudStorage/GoogleDrive-demo@contoh.id/kerja.key", "Library/Application Support",
        "Pictures/Photos Library.photoslibrary/originals"] {
        let p = m.home(keep);
        let e = check(&p);
        // A case-sensitive disk reports odd-case paths as missing instead.
        assert!(e == Protected || e == Missing, "{keep}: {e:?}");
    }
    assert_eq!(check(Path::new("relatif/x")), Malformed);
    assert_eq!(check(&m.home("Documents/../Library/Keychains")), Malformed);
    assert_eq!(check(Path::new("/etc/passwd")), Outside);
    assert_eq!(check(&m.env.sys("/System/Applications/Mail.app")), Outside);
    assert_eq!(check(&m.home("tidak-ada/x")), Missing);
    // A link inside a cleanable folder must not lead out of it.
    std::os::unix::fs::symlink("/etc", m.home("Library/Caches/tipuan")).unwrap();
    assert_eq!(check(&m.home("Library/Caches/tipuan/passwd")), Outside);
    std::os::unix::fs::symlink(m.home("Library/Keychains"), m.home("Library/Caches/kunci")).unwrap();
    assert_eq!(check(&m.home("Library/Caches/kunci/login.keychain-db")), Protected);
    assert!(safety::check(&m.env, &m.home("Library/Caches/tipuan")).is_ok());
    assert_eq!(safety::check_permanent(&m.env, &m.home("Documents/unik.pdf")).unwrap_err(), Outside);
}

#[test]
fn duplicates_keep_at_least_one_true_copy() {
    let m = mac();
    let mut gs = clutter::duplicates(&m.env, &m.p);
    assert_eq!(gs.len(), 1);
    assert_eq!(gs[0].items.len(), 3, "isi pustaka Foto tidak boleh ikut: {:?}", labels(&gs));

    select_all(&mut gs);
    let r = clean::clean(&m.env, &gs, &m.p);
    assert_eq!((r.removed, r.failed.len()), (0, 3));

    // One selected copy was edited after the scan: it is no longer a duplicate.
    gs[0].items[0].selected = false;
    let edited = gs[0].items[1].path.clone();
    fs::write(&edited, b"versi baru").unwrap();
    let r = clean::clean(&m.env, &gs, &m.p);
    assert_eq!((r.removed, r.failed.len()), (1, 1));
    assert!(edited.exists() && gs[0].items[0].path.exists());
}

#[test]
fn similar_images_group_resized_copies() {
    let m = mac();
    let gs = clutter::similar_images(&m.env, &m.p);
    assert_eq!(gs.len(), 1);
    assert_eq!(labels(&gs), ["pantai.png", "pantai-kecil.jpg"]);
}

#[test]
fn large_old_and_downloads() {
    let m = mac();
    let gs = clutter::large_and_old(&m.env, &m.p);
    assert_eq!(labels(&gs), ["liburan.mp4", "skripsi-lama.zip"]);
    assert!(labels(&clutter::downloads(&m.env, &m.p)).contains(&"Pemasang.dmg"));
}

#[test]
fn uninstall_leaves_the_sibling_app_alone() {
    let m = mac();
    let list = apps::list(&m.env, &m.p);
    assert!(list.iter().all(|a| a.id != "com.apple.mail"));
    let app = list.iter().find(|a| a.name == "Lukisan").unwrap();
    let plan = apps::uninstall_plan(&m.env, app, &m.p);
    assert!(!labels(&plan).iter().any(|l| l.contains("beta")), "{:?}", labels(&plan));
    assert_eq!(labels(std::slice::from_ref(group(&plan, "Mungkin terkait"))), ["Lukisan"]);

    let r = clean::clean(&m.env, &plan, &m.p);
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert!(!app.path.exists() && !m.home("Library/Preferences/com.contoh.lukisan.plist").exists());
    assert!(m.env.sys("/Applications/Lukisan Beta.app").exists());
    assert!(m.home("Library/Caches/com.contoh.lukisan.beta").exists());
    assert!(m.home("Library/Application Support/Lukisan").exists());
}

#[test]
fn leftovers_ignore_installed_vendors() {
    let m = mac();
    let gs = apps::leftovers(&m.env, &m.p);
    let all = labels(&gs);
    assert!(all.contains(&"net.lama.pemutar") && all.contains(&"net.lama.pemutar.plist"));
    assert!(!all.iter().any(|l| l.contains("lukisan") || l.contains("apple")), "{all:?}");
}

#[test]
fn protection_flags_only_suspicious_items() {
    let m = mac();
    let gs = protection::scan(&m.env, &m.p);
    let mine = group(&gs, "Item mencurigakan");
    assert_eq!(labels(std::slice::from_ref(mine)), ["com.apple.updater.plist"]);
    assert!(mine.items[0].note.contains("mengunduh lalu menjalankan"));
    assert_eq!(group(&gs, "Item sistem mencurigakan").removal, Removal::ReadOnly);
    assert_eq!(group(&gs, "Berkas terdeteksi").items.len(), 1);
}

#[test]
fn privacy_never_offers_bookmarks() {
    let m = mac();
    let gs = privacy::scan(&m.env, &m.p);
    let all = labels(&gs);
    assert!(all.contains(&"History") && all.contains(&"History-journal") && all.contains(&"cookies.sqlite"));
    assert!(!all.contains(&"Bookmarks") && !all.contains(&"places.sqlite"));
    assert!(gs.iter().flat_map(|g| &g.items).all(|i| !i.selected));
}

#[test]
fn emptying_trash_is_permanent_and_name_clashes_are_kept_apart() {
    let m = mac();
    fs::write(m.home("Documents/lama.mov"), b"lain").unwrap();
    clean::trash(&m.env, &m.home("Documents/lama.mov")).unwrap();
    assert!(m.home(".Trash/lama.mov 2").exists());
    let mut gs = junk::trash_bin(&m.env, &m.p);
    select_all(&mut gs);
    let r = clean::clean(&m.env, &gs, &m.p);
    assert_eq!((r.removed, r.trashed), (2, false));
    assert_eq!(fsutil::children(&m.home(".Trash")).len(), 0);
}

#[test]
fn lens_sizes_add_up_and_cloud_is_found() {
    let m = mac();
    let t = lens::scan(&m.env.home, &m.p).unwrap();
    assert_eq!(t.size, t.children.iter().map(|c| c.size).sum::<u64>() + t.other.1);
    assert!(t.children.windows(2).all(|w| w[0].size >= w[1].size));
    let c = cloud::scan(&m.env, &m.p);
    assert_eq!((c[0].provider, c[1].provider, c[1].account.as_str()), ("iCloud Drive", "Google Drive", "demo@contoh.id"));
}

#[test]
fn cancelled_clean_removes_nothing() {
    let m = mac();
    let gs = junk::scan(&m.env, &m.p);
    m.p.cancel();
    assert_eq!(clean::clean(&m.env, &gs, &m.p).removed, 0);
}

#[test]
fn versions_and_appcasts() {
    assert!(apps::newer("1.10", "1.9") && apps::newer("2.0.1", "2.0"));
    assert!(!apps::newer("2.0", "2.0.0") && !apps::newer("", "1"));
    let xml = r#"<rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"><channel>
        <item><enclosure sparkle:version="90" sparkle:shortVersionString="1.9"/></item>
        <item><sparkle:version>100</sparkle:version><sparkle:shortVersionString>1.10</sparkle:shortVersionString></item>
        <item><sparkle:channel>beta</sparkle:channel><sparkle:version>200</sparkle:version></item></channel></rss>"#;
    let r = apps::parse_appcast(xml, "15.0").unwrap();
    assert_eq!((r.build.as_str(), r.version.as_str()), ("100", "1.10"));
}

#[test]
fn parses_macos_command_output() {
    let b = monitor::parse_battery("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t87%; charging; 0:40 remaining");
    assert_eq!(b, Some(monitor::Battery { percent: 87, charging: true }));
    let d = performance::parse_disabled("disabled services = {\n\t\"com.a\" => disabled\n\t\"com.b\" => enabled\n\t\"com.c\" => true\n}");
    assert_eq!(d, ["com.a", "com.c"]);
    let p = protection::parse_permissions("kTCCServiceCamera|us.zoom.xos|2\nkTCCServiceMicrophone|a.b|0");
    assert_eq!((p[0].service.as_str(), p[0].allowed, p[1].allowed), ("Camera", true, false));
    assert_eq!(human(1_500_000), "1.5 MB");
}

#[test]
fn disk_map_removal_is_strict_and_updates_the_tree() {
    use safety::Refusal::*;
    let m = mac();
    let why = |p: std::path::PathBuf| safety::check_manual(&m.env, &p).unwrap_err();
    for rel in ["Library/Preferences/com.contoh.lukisan.plist", "Library/Caches/com.apple.Safari", ".cache2"] {
        fs::create_dir_all(m.home(".cache2")).unwrap();
        assert_eq!(why(m.home(rel)), AppData, "{rel}");
    }
    assert_eq!(why(m.home(".Trash/lama.mov")), InTrash);
    assert_eq!(why(m.env.sys("/Applications/Lukisan.app")), IsApp);
    assert_eq!(why(m.home("Documents")), Protected);

    let mut tree = lens::scan(&m.env.home, &m.p).unwrap();
    let before = tree.size;
    let mut g = Group::new("Dipilih", "", Safety::Safe);
    g.manual = true;
    g.push(m.home("Documents/arsip"), 1, "");
    g.push(m.home("Library/Preferences/com.contoh.lukisan.plist"), 1, "");
    let r = clean::clean(&m.env, &[g], &m.p);
    assert_eq!((r.removed, r.failed.len()), (1, 1));
    assert!(m.home("Library/Preferences/com.contoh.lukisan.plist").exists());

    let freed = lens::detach(&mut tree, &m.home("Documents/arsip"));
    assert!(freed > 1_000_000 && tree.size == before - freed);
    let at = lens::locate(&tree, &m.home("Documents/arsip"));
    assert_eq!(tree.children[at[0]].name, "Documents");
    assert_eq!(at.len(), 1);
}

#[test]
fn full_disk_access_is_probed() {
    use std::os::unix::fs::PermissionsExt;
    let m = mac();
    assert_eq!(access::full_disk(&m.env), access::Access::Unknown);
    let db = m.home("Library/Application Support/com.apple.TCC/TCC.db");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    fs::write(&db, b"").unwrap();
    assert_eq!(access::full_disk(&m.env), access::Access::Granted);
    fs::set_permissions(&db, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&db).is_err() { // root can read everything
        assert_eq!(access::full_disk(&m.env), access::Access::Missing);
    }
}

#[test]
fn alerts_wait_for_persistence_and_do_not_nag() {
    use monitor::{Alerts, Problem::*};
    use std::time::{Duration, Instant};
    let (mut a, t) = (Alerts::default(), Instant::now());
    let low = [(Disk, "penuh".to_owned()), (Uptime, "lama".to_owned())];
    assert!(a.update(&low, t).is_empty() && a.update(&low, t).is_empty());
    assert_eq!(a.update(&low, t), ["penuh"]);
    assert!(a.update(&low, t + Duration::from_secs(3600)).is_empty());
    assert_eq!(a.update(&low, t + Duration::from_secs(7 * 3600)), ["penuh"]);
    let mut b = Alerts::default();
    b.update(&low, t);
    b.update(&low, t);
    b.update(&[], t);
    assert!(b.update(&low, t).is_empty(), "hitungan harus diulang setelah pulih");
}

#[test]
fn reads_sips_dimensions() {
    assert_eq!(clutter::parse_sips("/x/a.heic\n  pixelWidth: 4032\n  pixelHeight: 3024\n"), Some((4032, 3024)));
    assert_eq!(clutter::parse_sips("Error: bukan gambar"), None);
}

#[test]
fn system_caches_exclude_apple_and_stay_in_their_folders() {
    use safety::Refusal::*;
    let m = mac();
    let mut gs = junk::system(&m.env, &m.p);
    assert_eq!(labels(&gs), ["com.contoh.layanan", "Contoh 'Aneh'"]);
    assert!(gs.iter().flat_map(|g| &g.items).all(|i| !i.selected));

    let check = |p: &str| safety::check_system(&m.env, &m.env.sys(p)).unwrap_err();
    assert_eq!(check("/Library/Caches"), Outside);
    assert_eq!(check("/Library/Caches/com.contoh.layanan/data"), Outside);
    assert_eq!(check("/Library/LaunchDaemons/com.contoh.daemon.plist"), Outside);
    assert_eq!(check("/Library/Caches/../LaunchDaemons"), Malformed);
    assert_eq!(check("/Library/Caches/a\nb"), Malformed);
    assert_eq!(check("/Library/Logs/DiagnosticReports"), Protected);
    assert_eq!(check("/Library/Caches/com.apple.penting"), Protected);

    // A link in the shared cache folder is removed itself, not what it points to.
    std::os::unix::fs::symlink(m.home("Documents"), m.env.sys("/Library/Caches/tautan")).unwrap();
    let extra = Item { path: m.env.sys("/Library/Caches/tautan"), size: 0, label: "tautan".into(), note: String::new(), selected: true };
    gs[0].items.push(extra);
    // An item smuggled into an admin group is refused.
    let foreign = Item { path: m.home("Documents/unik.pdf"), size: 0, label: "x".into(), note: String::new(), selected: true };
    gs[0].items.push(foreign);
    select_all(&mut gs);
    let r = clean::clean(&m.env, &gs, &m.p);
    assert_eq!((r.removed, r.failed.len(), r.trashed), (3, 1, false));
    assert!(m.home("Documents/unik.pdf").exists());
    assert!(m.env.sys("/Library/Caches/com.apple.penting/data").exists());
}

#[test]
fn appcast_respects_system_requirements() {
    let xml = r#"<rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"><channel>
        <item><sparkle:version>300</sparkle:version><sparkle:minimumSystemVersion>16.0</sparkle:minimumSystemVersion><enclosure url="https://x/c.zip"/></item>
        <item><sparkle:version>400</sparkle:version><enclosure url="https://x/d.exe" sparkle:os="windows"/></item>
        <item><sparkle:version>200</sparkle:version>
          <enclosure url="https://x/b.zip?v=1" sparkle:edSignature="c2ln"/>
          <sparkle:deltas><enclosure url="https://x/b.delta" sparkle:edSignature="ZA=="/></sparkle:deltas></item></channel></rss>"#;
    let r = apps::parse_appcast(xml, "15.2").unwrap();
    assert_eq!((r.build.as_str(), r.url.as_str(), r.signature.as_str()), ("200", "https://x/b.zip?v=1", "c2ln"));
    assert_eq!(apps::parse_appcast(xml, "16.1").unwrap().build, "300");

    let m = mac();
    let mut app = apps::read_app(&m.env.sys("/Applications/Lukisan.app")).unwrap();
    assert!(apps::update_for(&app, r.clone()).is_none(), "build 210 sudah lebih baru");
    app.build = "150".into();
    assert!(apps::update_for(&app, r.clone()).unwrap().blocked.is_some(), "tanpa kunci harus ditolak");
    app.key = Some("kunci".into());
    assert!(apps::update_for(&app, r.clone()).unwrap().blocked.is_none());
    for url in ["http://x/b.zip", "https://x/b.pkg"] {
        assert!(apps::update_for(&app, apps::Release { url: url.into(), ..r.clone() }).unwrap().blocked.is_some());
    }
}

#[test]
fn update_signature_must_match() {
    // RFC 8032, test vector 3.
    let hex = |s: &str| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect::<Vec<_>>();
    let b64 = |v: &[u8]| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, v);
    let key = b64(&hex("fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025"));
    let sig = b64(&hex("6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a"));
    let f = tempfile::NamedTempFile::new().unwrap();
    fs::write(f.path(), hex("af82")).unwrap();
    assert_eq!(install::verify_archive(&key, &sig, f.path()), Ok(()));
    fs::write(f.path(), hex("af83")).unwrap();
    assert!(install::verify_archive(&key, &sig, f.path()).is_err());
    fs::write(f.path(), hex("af82")).unwrap();
    assert!(install::verify_archive(&key, "", f.path()).is_err());
    assert!(install::verify_archive("bukan kunci", &sig, f.path()).is_err());
}

#[test]
fn update_swap_replaces_the_app_and_survives_failure() {
    let m = mac();
    let old = apps::read_app(&m.env.sys("/Applications/Lukisan.app")).unwrap();
    let box_ = tempfile::tempdir().unwrap();
    let new = box_.path().join("folder/Lukisan.app");
    fs::create_dir_all(new.join("Contents")).unwrap();
    let info = fs::read_to_string(old.path.join("Contents/Info.plist")).unwrap().replace(">210<", ">220<");
    fs::write(new.join("Contents/Info.plist"), info).unwrap();

    assert!(install::find_app(box_.path(), &old, "230").is_err(), "versi berbeda dari yang diumumkan");
    let other = apps::read_app(&m.env.sys("/Applications/Catatan.app")).unwrap();
    assert!(install::find_app(box_.path(), &other, "220").is_err(), "aplikasi lain");
    let found = install::find_app(box_.path(), &old, "220").unwrap();

    assert!(install::swap(&m.env, &old, &box_.path().join("tidak-ada.app")).is_err());
    assert_eq!(apps::read_app(&old.path).unwrap().build, "210", "kegagalan tidak boleh merusak aplikasi");

    install::swap(&m.env, &old, &found).unwrap();
    assert_eq!(apps::read_app(&old.path).unwrap().build, "220");
    assert!(m.home(".Trash/Lukisan (versi lama 2.1).app/Contents/MacOS/Lukisan").exists());
    let left = fsutil::children(&m.env.sys("/Applications"));
    assert_eq!(left.len(), 3, "tidak boleh ada berkas sementara: {left:?}");
    assert_eq!(install::parse_team("Identifier=a\nTeamIdentifier=ABC123\n"), Some("ABC123"));
    assert_eq!(install::parse_team("TeamIdentifier=not set"), None);
}

/// Uses the real `sips`, so it only runs on a Mac.
#[cfg(target_os = "macos")]
#[test]
fn heic_photos_match_their_originals() {
    let m = mac();
    let heic = m.home("Pictures/pantai-iphone.heic");
    let done = std::process::Command::new("/usr/bin/sips").args(["-s", "format", "heic"])
        .arg(m.home("Pictures/pantai.png")).arg("--out").arg(&heic).output().unwrap();
    assert!(heic.exists(), "{}", String::from_utf8_lossy(&done.stderr));
    let gs = clutter::similar_images(&m.env, &m.p);
    assert!(labels(&gs).contains(&"pantai-iphone.heic"), "{:?}", labels(&gs));
}

#[test]
fn app_icons_are_read_and_broken_ones_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("Contoh.app");
    std::fs::create_dir_all(app.join("Contents/Resources")).unwrap();
    std::fs::write(app.join("Contents/Info.plist"), br#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>id.contoh</string><key>CFBundleIconFile</key><string>Ikon</string></dict></plist>"#).unwrap();
    let app = apps::read_app(&app).unwrap();
    assert!(apps::icon(&app).is_none(), "tanpa berkas ikon");

    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_pixel(128, 128, image::Rgba([10, 200, 30, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = png.into_inner();
    let mut icns = b"icns".to_vec();
    icns.extend((png.len() as u32 + 24).to_be_bytes());
    icns.extend(b"TOC \0\0\0\x08ic07");
    icns.extend((png.len() as u32 + 8).to_be_bytes());
    icns.extend(&png);
    let file = app.path.join("Contents/Resources/Ikon.icns");
    std::fs::write(&file, &icns).unwrap();
    let (w, h, px) = apps::icon(&app).unwrap();
    assert_eq!((w, h, &px[..4]), (128, 128, &[10, 200, 30, 255][..]));

    for broken in [&icns[..40], b"icns", b"icns\0\0\0\0ic07\0\0\0\0", b"icns\0\0\0\0ic07\xff\xff\xff\xff"] {
        std::fs::write(&file, broken).unwrap();
        assert!(apps::icon(&app).is_none());
    }
}

#[test]
fn reads_what_the_menu_shows() {
    let v = vitals::memory("Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                    5000.\nPages active:                 100.\nPages wired down:              20.\nPages occupied by compressor:  3.\n").unwrap();
    assert_eq!((v.active, v.wired, v.compressed), (1_638_400, 327_680, 49_152));
    assert_eq!(vitals::free_memory("Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                    5000.\n"), Some(81_920_000));

    let ioreg = r#"<?xml version="1.0"?><plist version="1.0"><array><dict><key>CycleCount</key><integer>61</integer><key>MaxCapacity</key><integer>100</integer><key>AppleRawMaxCapacity</key><integer>4650</integer><key>DesignCapacity</key><integer>5000</integer><key>Temperature</key><integer>2940</integer></dict></array></plist>"#;
    let p = vitals::power("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t79%; discharging; 2:12 remaining present: true", ioreg).unwrap();
    assert_eq!((p.battery.percent, p.minutes, p.cycles, p.health, p.temperature), (79, Some(132), Some(61), Some(93), Some(29.4)));
    let p = vitals::power("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged; 0:00 remaining present: true", "").unwrap();
    assert_eq!((p.minutes, p.health), (None, None));
    let p = vitals::power("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t50%; discharging; (no estimate) present: true", "").unwrap();
    assert_eq!(p.minutes, None);
    assert_eq!(vitals::power("Now drawing from 'AC Power'", ""), None);

    let ports = "\nHardware Port: Ethernet\nDevice: en5\nEthernet Address: a\n\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: b\n\nVLAN Configurations\n";
    let route = |i: &str| format!("   route to: default\n  interface: {i}\n      flags: <UP>\n");
    assert_eq!(vitals::link(&route("en0"), ports).as_deref(), Some("Wi-Fi"));
    assert_eq!(vitals::link(&route("utun4"), ports).as_deref(), Some("VPN"));
    assert_eq!(vitals::link(&route("en9"), ports).as_deref(), Some("en9"));
    assert_eq!(vitals::link("", ports), None);

    let device = |name: &str, facts: &str| format!("<dict><key>{name}</key><dict>{facts}</dict></dict>");
    let report = |key: &str, devices: String| format!(r#"<?xml version="1.0"?><plist version="1.0"><array><dict><key>_items</key><array><dict><key>{key}</key><array>{devices}</array></dict></array></dict></array></plist>"#);
    let level = |k: &str, v: &str| format!("<key>{k}</key><string>{v}</string>");
    let new = report("device_connected", device("Buds", &(level("device_batteryLevelLeft", "90%") + &level("device_batteryLevelRight", "71%"))) + &device("Phone", ""));
    let found: Vec<_> = vitals::bluetooth(&new).into_iter().map(|d| (d.name, d.battery)).collect();
    assert_eq!(found, [("Buds".to_owned(), Some(71)), ("Phone".to_owned(), None)]);
    let old = report("device_title", device("On", &level("device_isconnected", "attrib_Yes")) + &device("Off", &level("device_isconnected", "attrib_No")));
    assert_eq!(vitals::bluetooth(&old).len(), 1);

    let s = vitals::parse_speed("{\n  \"base_rtt\" : 21.5,\n  \"dl_throughput\" : 152030400,\n  \"ul_throughput\" : 20100000\n}").unwrap();
    assert_eq!((s.down, s.up), (152_030_400.0, 20_100_000.0));
    assert_eq!(vitals::parse_speed("{}"), None);
}

#[test]
fn helpers_count_towards_their_app() {
    let p = |pid, exe: &str, cpu, mem| (pid, "proses".to_owned(), Some(std::path::PathBuf::from(exe)), cpu, mem);
    let mut v = monitor::consumers([
        p(50, "/Applications/A.app/Contents/Frameworks/X.framework/Helpers/A Helper.app/Contents/MacOS/A Helper", 2.0, 10),
        p(70, "/Applications/A.app/Contents/MacOS/A", 1.0, 5),
        p(80, "/usr/libexec/x", 0.0, 7),
    ].into_iter());
    v.sort_by_key(|c| c.mem);
    assert_eq!((v[0].name.as_str(), v[0].app.is_none()), ("proses", true));
    assert_eq!((v[1].name.as_str(), v[1].pid, v[1].cpu, v[1].mem), ("A", 70, 3.0, 15));
}

#[test]
fn startup_check_agrees_with_the_full_scan() {
    let m = mac();
    let s = protection::startup(&m.env);
    assert_eq!(s.checked, 4);
    assert_eq!(s.suspicious.len(), 2);
}

/// Reads the Mac the tests run on, which no example text can stand in for.
#[test]
#[cfg(target_os = "macos")]
fn reads_this_mac() {
    if std::env::var_os("SAPU_ROOT").is_some() {
        return;
    }
    let v = vitals::Reader::default().read(&Env::detect().unwrap());
    println!("{v:#?}");
    assert!(!v.model.is_empty() && !v.chip.is_empty());
    assert!(v.pressure.is_some_and(|p| p < 100));
    assert!(v.memory.is_some_and(|m| m.active > 0 && m.wired > 0));
    assert!(v.link.is_some());
}

#[test]
fn code_history_kept_among_caches_is_never_offered() {
    let m = mac();
    let write = |rel: &str| {
        fs::create_dir_all(m.home(rel).parent().unwrap()).unwrap();
        fs::write(m.home(rel), [1u8; 9000]).unwrap();
    };
    for f in ["JetBrains/IntelliJIdea2026.1/LocalHistory/changes.dat", "JetBrains/IntelliJIdea2026.1/index/a.dat", "JetBrains/Toolbox/b.dat",
        "Google/AndroidStudio2026.1/LocalHistory/changes.dat", "Google/Chrome/c.dat"] {
        write(&format!("Library/Caches/{f}"));
    }
    let r = clean::clean(&m.env, &junk::scan(&m.env, &m.p), &m.p);
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    for ide in ["JetBrains/IntelliJIdea2026.1", "Google/AndroidStudio2026.1"] {
        assert!(m.home(&format!("Library/Caches/{ide}/LocalHistory/changes.dat")).exists());
    }
    for gone in ["JetBrains/IntelliJIdea2026.1/index", "JetBrains/Toolbox", "Google/Chrome"] {
        assert!(!m.home(&format!("Library/Caches/{gone}")).exists(), "{gone}");
    }
}

#[test]
fn the_last_similar_picture_stays() {
    let m = mac();
    let mut gs = clutter::similar_images(&m.env, &m.p);
    let g = &mut gs[0];
    g.items.iter_mut().skip(1).for_each(|i| i.selected = true);
    fs::remove_file(&g.items[0].path).unwrap();
    let r = clean::clean(&m.env, &gs[..1], &m.p);
    assert_eq!((r.removed, r.failed.len()), (0, gs[0].items.len() - 1));
    assert!(gs[0].items[1].path.exists());
}

#[test]
fn apps_one_folder_deep_can_be_removed_but_nothing_inside_apps() {
    let m = mac();
    let check = |p: &str| {
        let p = m.env.sys(p);
        fs::create_dir_all(&p).unwrap();
        safety::check(&m.env, &p)
    };
    assert!(check("/Applications/Utilities/Alat.app").is_ok());
    assert!(check("/Applications/Luar.app/Dalam.app").is_err());
    assert!(check("/Applications/A/B/Terlalu Dalam.app").is_err());
    assert!(check("/Applications/Utilities").is_err());
}

#[test]
fn trash_lists_empty_files_but_not_finders_notes() {
    let m = mac();
    fs::write(m.home(".Trash/kosong.txt"), "").unwrap();
    fs::write(m.home(".Trash/.DS_Store"), "x").unwrap();
    let gs = junk::trash_bin(&m.env, &m.p);
    let all = labels(&gs);
    assert!(all.contains(&"kosong.txt") && !all.contains(&".DS_Store"));
}

#[test]
fn silent_update_servers_are_not_mistaken_for_up_to_date() {
    let m = mac();
    let mut app = apps::list(&m.env, &m.p).remove(0);
    app.feed = None;
    assert!(apps::updates(std::slice::from_ref(&app), &m.p).unwrap().is_empty());
    app.feed = Some("https://localhost:1/appcast.xml".into());
    assert!(apps::updates(&[app], &m.p).is_err());
}

#[test]
fn an_app_that_cannot_be_removed_keeps_its_files() {
    use std::os::unix::fs::PermissionsExt;
    let m = mac();
    let app = apps::list(&m.env, &m.p).into_iter().find(|a| a.name == "Lukisan").unwrap();
    let mut plan = apps::uninstall_plan(&m.env, &app, &m.p);
    select_all(&mut plan);
    let dir = m.env.sys("/Applications");
    let lock = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    lock(0o555);
    let r = clean::clean(&m.env, &plan, &m.p);
    lock(0o755);
    assert!(app.path.exists() && r.removed == 0 && r.failed.len() == 1, "{r:?}");
    assert!(m.home("Library/Preferences/com.contoh.lukisan.plist").exists());
    assert!(m.home("Library/Application Support/Lukisan").exists());
}

#[test]
fn traffic_through_a_vpn_counts_once() {
    let counted: Vec<_> = ["lo0", "en0", "en7", "utun3", "ppp0", "bridge0", "pdp_ip0"].into_iter().filter(|n| monitor::carries_traffic(n)).collect();
    assert_eq!(counted, ["en0", "en7", "pdp_ip0"]);
}

#[test]
fn removed_things_can_be_put_back() {
    let m = mac();
    let mut gs = junk::scan(&m.env, &m.p);
    select_all(&mut gs);
    let r = clean::clean(&m.env, &gs, &m.p);
    assert!(r.removed > 5 && r.trashed, "{r:?}");
    let all = history::load(&m.env);
    assert_eq!((all.len(), all[0].entries.len()), (2, r.removed));
    let e = all[0].entries.iter().find(|e| e.path.ends_with("com.contoh.lukisan")).unwrap();
    assert!(e.state == history::State::InTrash && e.size > 0);
    history::restore(&m.env, e).unwrap();
    assert!(m.home("Library/Caches/com.contoh.lukisan/thumbs.db").exists());
    // Known to be back, also after a restart, and not done twice.
    let again = history::load(&m.env);
    assert_eq!(again[0].entries.iter().find(|x| x.path == e.path).unwrap().state, history::State::Restored);
    assert!(history::restore(&m.env, e).is_err());

    // Something new in the old place is not replaced.
    let e = again[0].entries.iter().find(|e| e.path.ends_with("Logs/Catatan")).unwrap();
    fs::write(&e.path, "baru").unwrap();
    assert!(history::restore(&m.env, e).is_err());
    assert_eq!(fs::read_to_string(&e.path).unwrap(), "baru");
}

#[test]
fn a_namesake_in_the_trash_is_not_mistaken_for_what_was_removed() {
    let m = mac();
    let e = history::load(&m.env)[0].entries[0].clone();
    assert_eq!(e.state, history::State::InTrash);
    let bin = m.home(".Trash/lama.mov");
    fs::rename(&bin, m.home("asli")).unwrap();
    fs::write(&bin, "lain").unwrap();
    assert_eq!(history::load(&m.env)[0].entries[0].state, history::State::Gone);
    assert!(history::restore(&m.env, &e).is_err() && bin.exists());
}

#[test]
fn old_and_odd_history_lines_are_harmless() {
    let m = mac();
    fs::write(m.home("Library/Logs/Sapu/history.log"), "1700000000\tTrash\t/a/b\nrusak\n\n5\n1800000000\tTrash\t/etc/x\t1\t2\t/etc/hosts\n").unwrap();
    let all = history::load(&m.env);
    assert_eq!(all.iter().map(|b| b.entries.len()).sum::<usize>(), 2);
    assert!(all.iter().flat_map(|b| &b.entries).all(|e| e.state == history::State::Gone && history::restore(&m.env, e).is_err()));
}

#[test]
fn exceptions_are_neither_offered_nor_removed() {
    let m = mac();
    let caches = m.home("Library/Caches/org.catatan.mac");
    let mut old = junk::scan(&m.env, &m.p);
    select_all(&mut old);
    // Something deep inside keeps the folder around it, too.
    let env = rules::change(&m.env, &caches.join("data"), true).unwrap();
    let env = rules::change(&env, &m.env.sys("/Applications/Lukisan.app"), true).unwrap();
    assert_eq!(env.rules.list.len(), 2);

    // Results from before the change are refused at the last gate.
    clean::clean(&env, &old, &m.p);
    assert!(caches.join("data").exists() && m.home("Library/Caches/com.contoh.lukisan").exists());
    assert!(!m.home("Library/Caches/Homebrew").exists());
    let mut new = junk::scan(&env, &m.p);
    env.rules.filter(&env, &mut new);
    assert!(!labels(&new).iter().any(|l| l.contains("catatan") || l.contains("lukisan")), "{:?}", labels(&new));

    let app = apps::list(&env, &m.p).into_iter().find(|a| a.name == "Lukisan").unwrap();
    let mut plan = apps::uninstall_plan(&env, &app, &m.p);
    select_all(&mut plan);
    assert_eq!(clean::clean(&env, &plan, &m.p).removed, 0);
    assert!(m.home("Library/Application Support/Lukisan").exists());

    // Kept in a file, and undone the same way.
    let env = rules::change(&m.env, &caches.join("data"), false).unwrap();
    assert_eq!(env.rules.list.len(), 1);
    assert!(safety::check(&env, &caches).is_ok());
    assert!(rules::change(&env, &m.home("tidak-ada"), true).is_err());
}

#[test]
fn an_unreadable_list_of_exceptions_stops_all_removal() {
    let m = mac();
    let file = m.home("Library/Application Support/Sapu/kecuali");
    fs::create_dir_all(&file).unwrap(); // a folder where the list should be
    let mut env = m.env.clone();
    env.rules = std::sync::Arc::new(rules::Rules::load(&env));
    assert_eq!(safety::check(&env, &m.home("Library/Caches/Homebrew")), Err(safety::Refusal::Excluded));
}

#[test]
fn only_idle_projects_lose_their_build_output() {
    let m = mac();
    let gs = projects::scan(&m.env, &m.p);
    let all: Vec<_> = gs.iter().map(|g| (g.title.as_str(), m.env.pretty(&g.items[0].path), g.items.len())).collect();
    assert_eq!(all, [("Rust", "~/Proyek/alat-lama/target".into(), 1), ("Node.js", "~/Proyek/situs-lama/node_modules".into(), 1)]);
    assert!(gs.iter().flat_map(|g| &g.items).all(|i| !i.selected && safety::check(&m.env, &i.path).is_ok()));
}

#[test]
fn a_project_too_big_to_check_is_not_called_old() {
    let m = mac();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(90 * 86_400);
    let write = |rel: &str| {
        let p = m.home("Proyek/raksasa").join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "x").unwrap();
        fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
    };
    write("Cargo.toml");
    write("target/debug/raksasa");
    (0..5001).for_each(|i| write(&format!("src/{i}.rs")));
    let offered = || projects::scan(&m.env, &m.p).iter().flat_map(|g| &g.items).any(|i| i.path == m.home("Proyek/raksasa/target"));
    assert!(offered(), "semua isinya sudah dilihat dan semuanya lama");
    // Work from today, in a folder that comes after the limit.
    fs::create_dir(m.home("Proyek/raksasa/src/kini")).unwrap();
    fs::write(m.home("Proyek/raksasa/src/kini/baru.rs"), "x").unwrap();
    assert!(!offered());
}

#[test]
fn other_chromium_browsers_are_found() {
    let gs = privacy::scan(&mac().env, &Progress::default());
    let titles: Vec<_> = gs.iter().map(|g| (g.title.as_str(), g.requires_closed)).collect();
    assert!(titles.contains(&("Riwayat Brave", Some("Brave Browser"))) && titles.contains(&("Cookie Edge", Some("Microsoft Edge"))), "{titles:?}");
}

#[test]
fn reads_homebrew_and_release_answers() {
    let v = homebrew::parse(r#"note
{"formulae":[{"name":"jq","installed_versions":["1.6"],"current_version":"1.7.1","pinned":false,"pinned_version":null},
 {"name":"node","installed_versions":["20"],"current_version":"22","pinned":true}],
 "casks":[{"name":"visual-studio-code","installed_versions":["1.90"],"current_version":"1.95"},{"name":"--zap","installed_versions":["1"],"current_version":"2"}]}"#).unwrap();
    let names: Vec<_> = v.iter().map(|p| (p.name.as_str(), p.current.as_str(), p.latest.as_str(), p.cask)).collect();
    assert_eq!(names, [("visual-studio-code", "1.90", "1.95", true), ("jq", "1.6", "1.7.1", false)]);
    assert!(homebrew::parse("Error: x").is_none());

    assert_eq!(release::parse("https://github.com/a/b/releases/tag/v0.2.0").as_deref(), Some("0.2.0"));
    for bad in ["", "https://github.com/a/b/releases", "https://x/releases/tag/v1\" & do", "https://x/releases/tag/vbeta"] {
        assert!(release::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn schedules_survive_restarts_and_clock_changes() {
    let m = mac();
    let mut s = settings::Settings::load(&m.env);
    assert!(s.check_updates && !s.scan_due(u64::MAX));
    (s.scan_every, s.last_scan) = (7, 1_000_000);
    s.save(&m.env).unwrap();
    let s = settings::Settings::load(&m.env);
    assert!(!s.scan_due(1_000_000 + 6 * 86_400) && s.scan_due(1_000_000 + 7 * 86_400) && s.scan_due(5));
    fs::write(m.home("Library/Application Support/Sapu/setelan.json"), "{\"scan_every\":1, \"masa_depan\":true}").unwrap();
    assert_eq!(settings::Settings::load(&m.env).scan_every, 1);
}

#[test]
fn files_leave_the_mac_but_stay_in_icloud() {
    let m = mac();
    let video = m.home("Library/Mobile Documents/com~apple~CloudDocs/Video/pernikahan.mov");
    let mut gs = offload::scan(&m.env, &m.p);
    assert_eq!(labels(&gs), ["pernikahan.mov", "pindaian-2023.zip", "presentasi.mov"], "yang hanya ada di iCloud tidak ditawarkan");
    assert_eq!(gs[0].items.len(), 2);
    assert!(gs.iter().all(|g| g.selected() == 0 && g.removal == Removal::Offload));
    gs[0].items[0].selected = true;
    let len = video.metadata().unwrap().len();
    let r = clean::clean(&m.env, &gs, &m.p);
    assert_eq!((r.removed, r.trashed, r.failed.len()), (1, false, 0));
    // Still there with its size, only without contents here, and neither in the Trash nor in the history.
    assert!(video.metadata().is_ok_and(|x| x.len() == len && fsutil::is_placeholder(&x)));
    assert!(!m.home(".Trash/pernikahan.mov").exists());
    assert!(!history::load(&m.env).iter().flat_map(|b| &b.entries).any(|e| e.path == video));
    assert!(offload::evict(&m.env, &video).is_err(), "sudah dilepas");
    assert_eq!(offload::scan(&m.env, &m.p).iter().map(|g| g.items.len()).sum::<usize>(), 2);
}

#[test]
fn a_cancelled_offload_keeps_the_rest_on_the_list() {
    let m = mac();
    let mut gs = offload::scan(&m.env, &m.p);
    // Everything is chosen, but only the first file was reached.
    let mut reached = gs[..1].to_vec();
    reached[0].items.truncate(1);
    select_all(&mut gs);
    select_all(&mut reached);
    let r = clean::clean(&m.env, &reached, &m.p);
    offload::forget(&mut gs, &r.offloaded);
    assert_eq!(labels(&gs), ["pindaian-2023.zip", "presentasi.mov"]);

    m.p.cancel();
    let r = clean::clean(&m.env, &gs, &m.p);
    offload::forget(&mut gs, &r.offloaded);
    assert_eq!((r.removed, labels(&gs)), (0, vec!["pindaian-2023.zip", "presentasi.mov"]));
}

#[test]
fn only_uploaded_files_in_icloud_can_leave() {
    let m = mac();
    let drive = m.home("Library/Mobile Documents/com~apple~CloudDocs");
    std::os::unix::fs::symlink(m.home("Documents/unik.pdf"), drive.join("tautan.pdf")).unwrap();
    std::os::unix::fs::symlink(m.home("Movies"), drive.join("Film")).unwrap();
    for p in ["Documents/unik.pdf", "Movies/liburan.mp4", "Library/CloudStorage/GoogleDrive-demo@contoh.id/kerja.key", "Library/Mobile Documents/com~apple~CloudDocs/Video",
        "Library/Mobile Documents/com~apple~CloudDocs/tautan.pdf", "Library/Mobile Documents/com~apple~CloudDocs/Film/liburan.mp4", "Library/Mobile Documents/com~apple~CloudDocs/../../Keychains/login.keychain-db"] {
        assert!(offload::evict(&m.env, &m.home(p)).is_err(), "{p}");
    }
    assert!(!fsutil::is_placeholder(&m.home("Movies/liburan.mp4").metadata().unwrap()));
    let kept = drive.join("Arsip/pindaian-2023.zip");
    let env = rules::change(&m.env, &drive.join("Arsip"), true).unwrap();
    assert!(offload::evict(&env, &kept).is_err());
    assert!(!labels(&offload::scan(&env, &m.p)).contains(&"pindaian-2023.zip"));
}

fn sizes(day: u64, folders: &[(&str, u64)]) -> trend::Sizes {
    trend::Sizes { when: day * 86_400, full: true, floor: 50_000_000, folders: folders.iter().map(|(p, mb)| (p.to_string(), mb * 1_000_000)).collect() }
}

#[test]
fn growth_names_the_folder_responsible_once() {
    let old = sizes(1, &[("/h", 10_000), ("/h/Library", 5_000), ("/h/Library/Caches", 1_000), ("/h/Movies", 3_000), ("/h/Banyak", 900)]);
    let new = sizes(8, &[("/h", 19_000), ("/h/Library", 9_000), ("/h/Library/Caches", 4_900), ("/h/Library/Caches/x", 3_900), ("/h/Movies", 2_000),
        ("/h/Banyak", 3_900), ("/h/Banyak/a", 700), ("/h/Banyak/b", 90), ("/h/Baru", 2_050)]);
    let g: Vec<_> = trend::growth(&old, &new).into_iter().map(|g| (g.path, g.grew / 1_000_000)).collect();
    // `Banyak` grew in many small places, so it is named itself; `Movies` shrank.
    assert_eq!(g, [("/h/Library/Caches/x".to_owned(), 3_850), ("/h/Banyak".to_owned(), 3_000), ("/h/Baru".to_owned(), 2_000)]);
    assert!(trend::growth(&new, &new).is_empty());
    // The folder between them shrank elsewhere, which must not make one growth count twice.
    let old = sizes(1, &[("/h", 10_000), ("/h/Library", 5_000), ("/h/Library/a", 1_000), ("/h/Library/b", 3_000)]);
    let new = sizes(8, &[("/h", 12_000), ("/h/Library", 5_000), ("/h/Library/a", 3_000), ("/h/Library/b", 1_000)]);
    assert_eq!(trend::growth(&old, &new).iter().map(|g| g.path.as_str()).collect::<Vec<_>>(), ["/h/Library/a"]);
}

#[test]
fn measurements_thin_out_but_stay_comparable() {
    let mut t = trend::Trend::default();
    assert!(t.compare(7).is_none() && t.space_since(7).is_empty());
    for day in 100..200 {
        t.add_sizes(sizes(day, &[]));
        t.add_space(day * 86_400, day, 1);
        t.add_space(day * 86_400 + 3_600, day + 1, 1);
        assert!(t.sizes.len() <= 16, "{}", t.sizes.len());
        if day >= 145 {
            let age = |days| { let (a, b) = t.compare(days).unwrap(); (b.when - a.when) / 86_400 };
            assert_eq!((age(1), age(7)), (1, 7));
            assert!((30..=37).contains(&age(30)), "{}", age(30));
        }
    }
    assert_eq!((t.space.len(), t.space.last().unwrap().free, t.space_since(7).len()), (100, 200, 8));
    // Without the permission much was invisible, so the two say nothing about each other.
    t.add_sizes(trend::Sizes { full: false, ..sizes(200, &[]) });
    assert!(t.compare(7).is_none());
    // Written while the clock was wrong.
    t.add_space(90 * 86_400, 5, 1);
    assert_eq!(t.space.len(), 1);
}

#[test]
fn folders_are_measured_and_remembered() {
    let m = mac();
    let s = trend::measure(&m.env, true, &m.p).unwrap();
    let movies = m.home("Movies");
    assert_eq!(s.folders[movies.to_str().unwrap()], fsutil::size_of(&movies, &m.p));
    assert!(s.folders[m.env.home.to_str().unwrap()] > s.folders[movies.to_str().unwrap()]);
    assert!(s.folders.values().all(|v| *v >= s.floor));
    let mut t = trend::Trend::load(&m.env);
    assert_eq!((t.space.len(), t.sizes.len()), (43, 3));
    t.add_sizes(s);
    t.save(&m.env).unwrap();
    assert_eq!(trend::Trend::load(&m.env), t);
    m.p.cancel();
    assert!(trend::measure(&m.env, true, &m.p).is_none());
    fs::write(m.home("Library/Application Support/Sapu/ruang.json"), "{\"space\":[{").unwrap();
    assert_eq!(trend::Trend::load(&m.env), Default::default());
}

#[test]
fn sapu_only_replaces_its_own_bundle() {
    let m = mac();
    let exe = |app: &str| m.env.sys(app).join("Contents/MacOS/Sapu");
    assert!(release::own_app(&exe("/Applications/Lukisan.app")).is_err(), "aplikasi lain");
    assert!(release::own_app(Path::new("/usr/local/bin/sapu")).is_err());
    let info = r#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>id.sapu.app</string><key>CFBundleShortVersionString</key><string>0.3.0</string><key>CFBundleVersion</key><string>0.3.0</string></dict></plist>"#;
    for dir in ["/Applications/Sapu.app", "/private/var/folders/x/AppTranslocation/AB/d/Sapu.app"] {
        fs::create_dir_all(exe(dir)).unwrap();
        fs::write(m.env.sys(dir).join("Contents/Info.plist"), info).unwrap();
    }
    assert_eq!(release::own_app(&exe("/Applications/Sapu.app")).unwrap().version, "0.3.0");
    assert!(release::own_app(&exe("/private/var/folders/x/AppTranslocation/AB/d/Sapu.app")).is_err());
}

/// With the real `ditto` and `codesign`: a signed newer version goes in, anything else leaves the app alone.
#[test]
#[cfg(target_os = "macos")]
fn sapu_updates_itself() {
    use base64::Engine;
    use ed25519_dalek::Signer;
    let (m, box_) = (mac(), tempfile::tempdir().unwrap());
    let make = |app: &Path, version: &str| {
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::copy("/bin/echo", app.join("Contents/MacOS/Sapu")).unwrap();
        fs::write(app.join("Contents/Info.plist"), format!(r#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>Sapu</string><key>CFBundleIdentifier</key><string>id.sapu.app</string><key>CFBundleShortVersionString</key><string>{version}</string><key>CFBundleVersion</key><string>{version}</string></dict></plist>"#)).unwrap();
        assert!(std::process::Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(app).status().unwrap().success());
    };
    let own = m.env.sys("/Applications/Sapu.app");
    make(&own, "0.3.0");
    let secret = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let key = b64(secret.verifying_key().as_bytes());
    let release = |version: &str| {
        let app = box_.path().join(version).join("Sapu.app");
        make(&app, version);
        let zip = box_.path().join(format!("{version}.zip"));
        assert!(std::process::Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"]).arg(&app).arg(&zip).status().unwrap().success());
        let sig = b64(&secret.sign(&fs::read(&zip).unwrap()).to_bytes());
        (zip, sig)
    };
    let app = apps::read_app(&own).unwrap();
    let version = || apps::read_app(&own).unwrap().version;
    let ((new, new_sig), (old, old_sig)) = (release("0.4.0"), release("0.2.0"));
    assert!(release::replace(&m.env, &app, "0.4.0", &new, &old_sig, &key, &m.p).is_err(), "tanda tangan berkas lain");
    assert!(release::replace(&m.env, &app, "0.4.0", &new, &new_sig, release::KEY, &m.p).is_err(), "kunci lain");
    assert!(release::replace(&m.env, &app, "0.2.0", &old, &old_sig, &key, &m.p).is_err(), "versi lama");
    assert!(release::replace(&m.env, &app, "0.4.0", &old, &old_sig, &key, &m.p).is_err(), "versi lama yang mengaku baru");
    assert_eq!(version(), "0.3.0");
    assert_eq!(release::replace(&m.env, &app, "0.4.0", &new, &new_sig, &key, &m.p).as_deref(), Ok(own.as_path()));
    assert_eq!(version(), "0.4.0");
    assert!(m.home(".Trash/Sapu (versi lama 0.3.0).app").exists());
}
