//! Remembers how much space was free each day and how large the biggest folders were, to answer why a disk
//! filled up. Everything stays in one file on this Mac.

use crate::fsutil::{allocated, is_package, is_remote_dir};
use crate::lang::t;
use crate::{Env, Progress};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const FILE: &str = "Application Support/Sapu/ruang.json";
const DAY: u64 = 86_400;
/// Folders below this are not recorded.
const WORTH: u64 = 50_000_000;
/// How deep below home, `/Applications` and `/Library` folders get their own entry.
const DEPTH: usize = 5;
const MOST: usize = 400;
/// Less growth than this is noise.
const GREW: u64 = 100_000_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trend {
    /// One per day, oldest first.
    pub space: Vec<Space>,
    /// Oldest first; fewer the longer ago.
    pub sizes: Vec<Sizes>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub when: u64,
    pub free: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sizes {
    pub when: u64,
    /// Whether Sapu could read everything then. Otherwise a new permission would look like growth.
    pub full: bool,
    /// Folders missing from the list were smaller than this.
    pub floor: u64,
    pub folders: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Growth {
    pub path: String,
    pub size: u64,
    pub grew: u64,
}

impl Trend {
    pub fn load(env: &Env) -> Trend {
        fs::read(env.lib(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, env: &Env) -> Result<(), String> {
        crate::settings::write(&env.lib(FILE), &serde_json::to_string(self).map_err(|e| e.to_string())?)
    }

    /// The last figure of a day stands for that day.
    pub fn add_space(&mut self, now: u64, free: u64, total: u64) {
        // Anything later than now was written under a wrong clock.
        self.space.retain(|s| s.when <= now && s.when / DAY != now / DAY && now - s.when < 400 * DAY);
        self.space.push(Space { when: now, free, total });
    }

    /// Keeps one measurement for each of the last days, and one per week before that.
    pub fn add_sizes(&mut self, new: Sizes) {
        let now = new.when;
        let mut old = std::mem::take(&mut self.sizes);
        old.retain(|s| s.when <= now && s.when / DAY != now / DAY && now - s.when < 45 * DAY);
        old.sort_by_key(|s| s.when);
        let mut week = None;
        for s in old {
            // The oldest of a week stays the oldest as time goes on, so it survives until it is out of date.
            if now - s.when <= 8 * DAY || week != Some(s.when / DAY / 7) {
                week = Some(s.when / DAY / 7);
                self.sizes.push(s);
            }
        }
        self.sizes.push(new);
    }

    /// The figures on record from about `days` ago, or the oldest since.
    pub fn space_since(&self, days: u64) -> &[Space] {
        let Some(last) = self.space.last() else { return &[] };
        let from = self.space.iter().position(|s| s.when + days * DAY + DAY / 2 >= last.when).unwrap_or(0);
        &self.space[from..]
    }

    /// The newest measurement and the one to hold it against, about `days` older or as old as there is.
    pub fn compare(&self, days: u64) -> Option<(&Sizes, &Sizes)> {
        let new = self.sizes.last()?;
        // A morning and an evening differ by chance, so at least half a day has to lie between them.
        let mut old = self.sizes.iter().filter(|s| s.full == new.full && s.when + DAY / 2 <= new.when);
        let first = old.clone().next()?;
        Some((old.rfind(|s| s.when + days * DAY <= new.when + DAY / 2).unwrap_or(first), new))
    }
}

/// Which folders grew the most. Each is named as precisely as the growth allows, and none is part of another.
pub fn growth(old: &Sizes, new: &Sizes) -> Vec<Growth> {
    let grew = |path: &str, size: u64| {
        // It was smaller than the floor if it was not on the list, so this understates rather than overstates.
        size.saturating_sub(old.folders.get(path).copied().unwrap_or(old.floor))
    };
    let all: BTreeMap<&str, u64> = new.folders.iter().map(|(p, s)| (p.as_str(), grew(p, *s))).filter(|x| x.1 >= GREW).collect();
    // The folder in between may have grown too little, because something else in it shrank.
    let around = |p: &str| Path::new(p).ancestors().skip(1).filter_map(Path::to_str).find(|d| all.contains_key(d)).map(str::to_owned);
    fn visit<'a>(p: &'a str, all: &BTreeMap<&'a str, u64>, children: &BTreeMap<String, Vec<&'a str>>, out: &mut Vec<&'a str>) {
        let inside = children.get(p).map(Vec::as_slice).unwrap_or_default();
        // Naming the folders inside only helps if they explain most of it.
        if inside.iter().map(|c| all[c]).sum::<u64>() * 10 >= all[p] * 7 && !inside.is_empty() {
            inside.iter().for_each(|c| visit(c, all, children, out));
        } else {
            out.push(p);
        }
    }
    let (mut children, mut tops) = (BTreeMap::<String, Vec<&str>>::new(), vec![]);
    for p in all.keys() {
        match around(p) {
            Some(d) => children.entry(d).or_default().push(p),
            None => tops.push(*p),
        }
    }
    let mut named = vec![];
    tops.iter().for_each(|p| visit(p, &all, &children, &mut named));
    let mut out: Vec<_> = named.into_iter().map(|p| Growth { path: p.to_owned(), size: new.folders[p], grew: all[p] }).collect();
    out.sort_by(|a, b| b.grew.cmp(&a.grew).then_with(|| a.path.cmp(&b.path)));
    out
}

/// Sizes of the larger folders. `None` when cancelled, since half a measurement would look like shrinking.
pub fn measure(env: &Env, full: bool, p: &Progress) -> Option<Sizes> {
    p.set_stage(t("Mengukur folder", "Measuring folders"));
    let mut found = vec![];
    for root in [env.home.clone(), env.sys("/Applications"), env.sys("/Library")] {
        if let Ok(m) = fs::symlink_metadata(&root) && m.is_dir() {
            walk(&root, &m, m.dev(), 0, &mut found, p);
        }
    }
    if p.cancelled() {
        return None;
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    let floor = found.get(MOST).map_or(WORTH, |f| f.1);
    found.truncate(MOST);
    Some(Sizes { when: crate::settings::now(), full, floor, folders: found.into_iter().collect() })
}

fn walk(dir: &Path, m: &Metadata, dev: u64, depth: usize, found: &mut Vec<(String, u64)>, p: &Progress) -> u64 {
    if m.dev() != dev || is_remote_dir(m) || p.cancelled() {
        return 0;
    }
    // Inside a package there is nothing a person could act on.
    let below = if is_package(dir) && depth > 0 { DEPTH } else { depth } + 1;
    let mut size = 0;
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        p.tick();
        size += if m.is_dir() { walk(&e.path(), &m, dev, below, found, p) } else { allocated(&m) / m.nlink().max(1) };
    }
    if depth <= DEPTH && size >= WORTH && let Some(path) = dir.to_str() {
        found.push((path.to_owned(), size));
    }
    size
}

/// Asks macOS to let everything else go first on this thread.
pub fn yield_to_others() {
    #[cfg(target_os = "macos")]
    {
        const QOS_CLASS_BACKGROUND: u32 = 0x09;
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
        }
        // SAFETY: only affects the calling thread; a failure leaves it at its usual priority.
        unsafe { pthread_set_qos_class_self_np(QOS_CLASS_BACKGROUND, 0) };
    }
}
