use crate::lang::t;
use crate::tf;
use crate::fsutil::{allocated, days, ext, hash, name, user_files};
use crate::{Env, Group, Progress, Safety, human};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const LARGE: u64 = 50_000_000;
const OLD_DAYS: u64 = 365;
/// Smaller duplicates are noise: licence texts, icons and the like.
const MIN_DUPLICATE: u64 = 4096;
const PROBE: u64 = 16 * 1024;

fn roots(env: &Env) -> Vec<PathBuf> {
    ["Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures"].iter().map(|d| env.home.join(d)).collect()
}

pub(crate) fn age_note(d: u64) -> String {
    match d {
        0..=30 => tf!("diubah {d} hari lalu", "changed {d} days ago"),
        31..=364 => tf!("diubah {} bulan lalu", "changed {} months ago", d / 30),
        _ => tf!("diubah {} tahun lalu", "changed {} years ago", d / 365),
    }
}

pub fn large_and_old(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Berkas besar & lama", "Large & old files"));
    let mut large = Group::new(t("Berkas besar", "Large files"), tf!("Di atas {}.", "Above {}.", human(LARGE)), Safety::Review);
    let mut old = Group::new(t("Berkas lama", "Old files"), t("Lebih dari 1 MB dan tidak diubah selama setahun.", "Over 1 MB and unchanged for a year."), Safety::Review);
    for r in roots(env) {
        user_files(&r, p, &mut |path, m| {
            let (size, d) = (allocated(&m), days(&m));
            if size >= LARGE {
                large.push(path, size, age_note(d));
            } else if size >= 1_000_000 && d >= OLD_DAYS {
                old.push(path, size, age_note(d));
            }
        });
    }
    let mut out = vec![large, old];
    out.iter_mut().for_each(|g| g.items.sort_by_key(|i| std::cmp::Reverse(i.size)));
    out.retain(|g| !g.items.is_empty());
    out
}

fn probe(path: &Path) -> std::io::Result<blake3::Hash> {
    let mut buf = Vec::new();
    std::fs::File::open(path)?.take(PROBE).read_to_end(&mut buf)?;
    Ok(blake3::hash(&buf))
}

/// Splits candidate sets by a key, dropping entries that end up alone or unreadable.
fn refine(sets: Vec<Vec<PathBuf>>, p: &Progress, key: fn(&Path) -> std::io::Result<blake3::Hash>) -> Vec<Vec<PathBuf>> {
    sets.into_par_iter()
        .flat_map_iter(|set| {
            let mut by: HashMap<_, Vec<PathBuf>> = HashMap::new();
            for f in set {
                if !p.cancelled() && let Ok(h) = key(&f) {
                    by.entry(h).or_default().push(f);
                }
            }
            by.into_values().filter(|v| v.len() > 1)
        })
        .collect()
}

pub fn duplicates(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Mencari duplikat", "Looking for duplicates"));
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut inodes = HashSet::new();
    for r in roots(env) {
        user_files(&r, p, &mut |path, m| {
            // Hard links share storage: removing one frees nothing.
            if m.len() >= MIN_DUPLICATE && inodes.insert((m.dev(), m.ino())) {
                by_size.entry(m.len()).or_default().push(path);
            }
        });
    }
    let sets = by_size.into_values().filter(|v| v.len() > 1).collect();
    p.set_stage(t("Membandingkan isi berkas", "Comparing file contents"));
    let sets = refine(refine(sets, p, probe), p, hash);

    let mut out: Vec<Group> = sets
        .into_iter()
        .filter_map(|mut set| {
            // Suggest keeping the shortest path; copies tend to have longer names.
            set.sort_by_key(|f| (f.as_os_str().len(), f.clone()));
            let size = allocated(&std::fs::metadata(&set[0]).ok()?);
            let mut g = Group::new(name(&set[0]), tf!("{} salinan identik", "{} identical copies", set.len()), Safety::Review);
            (g.keep_one, g.identical) = (true, true);
            for f in set {
                let folder = env.pretty(f.parent().unwrap_or(&f));
                g.push(f, size, folder);
            }
            Some(g)
        })
        .collect();
    out.sort_by(|a, b| b.total().cmp(&a.total()).then_with(|| a.title.cmp(&b.title)));
    out
}

struct Photo {
    path: PathBuf,
    size: u64,
    dims: (u32, u32),
    hash: u64,
}

/// No pure Rust HEIC decoder exists, so macOS makes a small JPEG with its own `sips` tool.
#[cfg(target_os = "macos")]
fn decode_heic(path: &Path) -> Option<(image::DynamicImage, (u32, u32))> {
    let sips = || std::process::Command::new("/usr/bin/sips");
    let info = sips().args(["-g", "pixelWidth", "-g", "pixelHeight"]).arg(path).output().ok()?;
    let dims = parse_sips(&String::from_utf8_lossy(&info.stdout))?;
    let dir = tempfile::tempdir().ok()?;
    let out = dir.path().join("kecil.jpg");
    sips().args(["-s", "format", "jpeg", "-Z", "256"]).arg(path).arg("--out").arg(&out).output().ok()?;
    Some((image::open(&out).ok()?, dims))
}

#[cfg(not(target_os = "macos"))]
fn decode_heic(_: &Path) -> Option<(image::DynamicImage, (u32, u32))> {
    None
}

/// Reads lines such as `  pixelWidth: 4032`.
pub fn parse_sips(out: &str) -> Option<(u32, u32)> {
    let get = |k: &str| out.lines().find_map(|l| l.trim().strip_prefix(k)?.trim().parse().ok());
    Some((get("pixelWidth:")?, get("pixelHeight:")?))
}

/// Difference hash: whether each pixel is brighter than its right neighbour in a 9x8 thumbnail.
fn dhash(path: &Path) -> Option<(u64, (u32, u32))> {
    let (img, dims) = if ["heic", "heif"].contains(&ext(path).as_str()) {
        decode_heic(path)?
    } else {
        let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
        let dims = (img.width(), img.height());
        (img, dims)
    };
    let small = img.resize_exact(9, 8, image::imageops::FilterType::Triangle).to_luma8();
    let (mut h, mut bright) = (0u64, 0);
    for y in 0..8 {
        for x in 0..8 {
            let on = small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0];
            h = h << 1 | on as u64;
            bright += on as u32;
        }
    }
    // Almost featureless pictures all look alike to this hash.
    (4..=60).contains(&bright).then_some((h, dims))
}

pub fn similar_images(env: &Env, p: &Progress) -> Vec<Group> {
    const MAX_DISTANCE: u32 = 6;
    p.set_stage(t("Membandingkan gambar", "Comparing images"));
    let mut files = vec![];
    for r in roots(env) {
        user_files(&r, p, &mut |path, m| {
            if ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif"].contains(&ext(&path).as_str()) {
                files.push((path, allocated(&m)));
            }
        });
    }
    let photos: Vec<Photo> = files
        .into_par_iter()
        .filter(|_| !p.cancelled())
        .filter_map(|(path, size)| dhash(&path).map(|(hash, dims)| Photo { path, size, dims, hash }))
        .collect();

    // Compare with each cluster's first member only, so clusters cannot drift.
    let mut clusters: Vec<Vec<Photo>> = vec![];
    for ph in photos {
        match clusters.iter_mut().find(|c| (c[0].hash ^ ph.hash).count_ones() <= MAX_DISTANCE) {
            Some(c) => c.push(ph),
            None => clusters.push(vec![ph]),
        }
    }
    clusters
        .into_iter()
        .filter(|c| c.len() > 1)
        .map(|mut c| {
            c.sort_by_key(|x| std::cmp::Reverse((x.dims.0 as u64 * x.dims.1 as u64, x.size)));
            let mut g = Group::new(name(&c[0].path), tf!("{} gambar mirip; kualitas terbaik di urutan pertama", "{} similar images; best quality first", c.len()), Safety::Review);
            g.keep_one = true;
            for x in c {
                g.push(x.path, x.size, format!("{}×{}", x.dims.0, x.dims.1));
            }
            g
        })
        .collect()
}

pub fn downloads(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Unduhan", "Downloads"));
    let mut installers = Group::new(t("Installer", "Installers"), t("Biasanya tidak diperlukan setelah aplikasi terpasang.", "Usually not needed once the app is installed."), Safety::Review);
    let mut archives = Group::new(t("Arsip", "Archives"), t("Berkas terkompresi.", "Compressed files."), Safety::Review);
    let mut old = Group::new(t("Unduhan lama", "Old downloads"), t("Tidak diubah lebih dari 90 hari.", "Unchanged for more than 90 days."), Safety::Review);
    user_files(&env.home.join("Downloads"), p, &mut |path, m| {
        let (size, d) = (allocated(&m), days(&m));
        let g = match ext(&path).as_str() {
            "dmg" | "pkg" | "mpkg" | "iso" | "xip" => &mut installers,
            "zip" | "rar" | "7z" | "gz" | "tgz" | "bz2" | "xz" | "tar" => &mut archives,
            _ if d >= 90 => &mut old,
            _ => return,
        };
        g.push(path, size, age_note(d));
    });
    let mut out = vec![installers, archives, old];
    out.iter_mut().for_each(|g| g.items.sort_by_key(|i| std::cmp::Reverse(i.size)));
    out.retain(|g| !g.items.is_empty());
    out
}
