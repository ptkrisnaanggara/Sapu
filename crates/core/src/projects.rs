//! Folders that build tools can make again, in projects nobody has touched for a while.

use crate::fsutil::{children, days, is_package, name, size_of};
use crate::lang::t;
use crate::{Env, Group, Progress, Safety, tf};
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const IDLE_DAYS: u64 = 30;
const DEPTH: u32 = 8;
/// Files and folders to look at per project. One with more is taken to be in use.
const LOOK_AT: usize = 5000;

/// Folder, the file beside it that proves what made it, and the tool.
const KINDS: &[(&str, &str, &str)] = &[
    ("node_modules", "package.json", "Node.js"), (".next", "package.json", "Node.js"), (".nuxt", "package.json", "Node.js"),
    ("target", "Cargo.toml", "Rust"),
    ("target", "pom.xml", "Java & Android"), ("build", "build.gradle", "Java & Android"), ("build", "build.gradle.kts", "Java & Android"),
    (".gradle", "settings.gradle", "Java & Android"), (".gradle", "settings.gradle.kts", "Java & Android"),
    ("build", "pubspec.yaml", "Flutter"), (".dart_tool", "pubspec.yaml", "Flutter"),
    ("Pods", "Podfile", "CocoaPods"),
    (".venv", "requirements.txt", "Python"), ("venv", "requirements.txt", "Python"), (".venv", "pyproject.toml", "Python"), ("venv", "pyproject.toml", "Python"),
];

fn made_by(dir: &Path, siblings: &HashSet<String>) -> Option<&'static str> {
    let n = name(dir);
    let kind = KINDS.iter().find(|k| k.0 == n && siblings.contains(k.1))?.2;
    // A folder of that name can also be the user's own.
    (kind != "Python" || dir.join("pyvenv.cfg").is_file()).then_some(kind)
}

/// Days since anything outside the folders above changed.
fn idle(project: &Path) -> u64 {
    let (mut newest, mut seen, mut stack) = (u64::MAX, 0, vec![project.to_owned()]);
    while let Some(dir) = stack.pop() {
        let all = children(&dir);
        let names: HashSet<String> = all.iter().map(|c| name(c)).collect();
        for c in all {
            let Ok(m) = c.symlink_metadata() else { continue };
            seen += 1;
            if m.is_file() {
                newest = newest.min(days(&m));
            } else if m.is_dir() && made_by(&c, &names).is_none() && (name(&c) == ".git" || !name(&c).starts_with('.')) && !dir.ends_with(".git") {
                stack.push(c);
            }
        }
        if newest < IDLE_DAYS {
            break;
        }
        if seen > LOOK_AT && !stack.is_empty() {
            return 0; // recent work may be in what was not looked at
        }
    }
    if newest == u64::MAX { 0 } else { newest }
}

pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Mencari proyek lama", "Looking for old projects"));
    const ELSEWHERE: &[&str] = &["Library", "Applications", "Movies", "Music", "Pictures", "Public"];
    let mut found: Vec<(PathBuf, &str)> = vec![];
    let mut stack: Vec<(PathBuf, u32)> = vec![(env.home.clone(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if p.cancelled() {
            return vec![];
        }
        let all = children(&dir);
        let names: HashSet<String> = all.iter().map(|c| name(c)).collect();
        for c in all {
            p.tick();
            let n = name(&c);
            if !c.symlink_metadata().is_ok_and(|m| m.is_dir()) || depth == 0 && ELSEWHERE.contains(&n.as_str()) {
                continue;
            }
            if let Some(kind) = made_by(&c, &names) {
                found.push((c, kind));
            } else if depth < DEPTH && !n.starts_with('.') && n != "node_modules" && !is_package(&c) {
                stack.push((c, depth + 1));
            }
        }
    }
    let mut items: Vec<_> = found.into_par_iter().filter_map(|(path, kind)| {
        let project = path.parent()?.to_owned();
        let d = idle(&project);
        if d < IDLE_DAYS || p.cancelled() {
            return None;
        }
        let size = size_of(&path, p);
        (size > 0).then(|| (kind, size, path, tf!("{}, {}", "{}, {}", env.pretty(&project), crate::clutter::age_note(d))))
    }).collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
    let mut out: Vec<Group> = vec![];
    for (kind, size, path, note) in items {
        let i = out.iter().position(|g| g.title == kind).unwrap_or_else(|| {
            out.push(Group::new(kind, t("Proyek yang tidak diubah selama sebulan lebih. Dibuat lagi oleh alatnya saat proyek dibangun; bisa perlu internet.", "Projects unchanged for over a month. The tools make these again when you build; that may need internet."), Safety::Review));
            out.len() - 1
        });
        out[i].push(path, size, note);
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.total()));
    out
}
