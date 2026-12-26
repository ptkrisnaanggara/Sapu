//! What was removed, and putting it back while it is still in the Trash. One line per item: time, how, path,
//! size, inode, and place in the Trash. Versions before 0.2 wrote the first three only.

use crate::lang::t;
use crate::{Env, Removal, tf};
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const FILE: &str = "Logs/Sapu/history.log";
const RESTORED: &str = "Restored";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub when: u64,
    pub path: PathBuf,
    pub size: u64,
    /// Place in the Trash and inode. The inode tells whether what lies there is still the same thing.
    trashed: Option<(PathBuf, u64)>,
    pub state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    InTrash,
    Restored,
    /// Deleted for good, or the Trash has been emptied since.
    Gone,
}

/// Everything removed by one click.
#[derive(Clone, Debug)]
pub struct Batch {
    pub when: u64,
    pub entries: Vec<Entry>,
}

/// Names that would break the line format are noted without a way back.
fn plain(p: &Path) -> Option<&str> {
    p.to_str().filter(|s| !s.contains(char::is_control))
}

fn append(env: &Env, line: &str) -> std::io::Result<()> {
    let file = env.lib(FILE);
    fs::create_dir_all(file.parent().unwrap())?;
    writeln!(fs::OpenOptions::new().create(true).append(true).open(file)?, "{line}")
}

/// Best effort: a failed note must not stop a clean. `trashed` is where the item is now.
pub(crate) fn note(env: &Env, when: u64, how: Removal, path: &Path, size: u64, trashed: Option<&Path>) {
    let mut line = format!("{when}\t{how:?}\t{}\t{size}", path.to_string_lossy().replace(char::is_control, "?"));
    if let (Some(_), Some((to, ino))) = (plain(path), trashed.and_then(|t| Some((plain(t)?, t.symlink_metadata().ok()?.ino())))) {
        line += &format!("\t{ino}\t{to}");
    }
    let _ = append(env, &line);
}

/// Newest first.
pub fn load(env: &Env) -> Vec<Batch> {
    let text = fs::read(env.lib(FILE)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut all: Vec<Entry> = vec![];
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (Some(when), Some(how), Some(path)) = (f.first().and_then(|w| w.parse().ok()), f.get(1), f.get(2)) else { continue };
        let trashed = f.get(4).and_then(|i| i.parse().ok()).zip(f.get(5)).map(|(ino, p)| (PathBuf::from(p), ino));
        if *how == RESTORED {
            if let Some(e) = all.iter_mut().rev().find(|e| e.trashed == trashed && e.state != State::Restored) {
                e.state = State::Restored;
            }
            continue;
        }
        all.push(Entry { when, path: path.into(), size: f.get(3).and_then(|s| s.parse().ok()).unwrap_or(0), trashed, state: State::Gone });
    }
    let mut out: Vec<Batch> = vec![];
    for mut e in all {
        if e.state == State::Gone && e.still_there() {
            e.state = State::InTrash;
        }
        match out.last_mut() {
            Some(b) if b.when == e.when => b.entries.push(e),
            _ => out.push(Batch { when: e.when, entries: vec![e] }),
        }
    }
    out.reverse();
    out
}

impl Entry {
    fn still_there(&self) -> bool {
        self.trashed.as_ref().is_some_and(|(p, ino)| match p.symlink_metadata() {
            Ok(m) => m.ino() == *ino,
            // Without Full Disk Access nobody can tell; trying is harmless.
            Err(e) => e.kind() == ErrorKind::PermissionDenied,
        })
    }
}

/// Moves an item back to where it was. Never replaces anything.
pub fn restore(env: &Env, e: &Entry) -> Result<(), String> {
    let gone = || t("sudah tidak ada di Tempat Sampah", "no longer in the Trash").to_owned();
    let (from, ino) = e.trashed.as_ref().ok_or_else(gone)?;
    let bin = env.home.join(".Trash").canonicalize().map_err(|e| e.to_string())?;
    if from.parent().and_then(|p| p.canonicalize().ok()) != Some(bin) {
        return Err(gone());
    }
    match from.symlink_metadata() {
        Ok(m) if m.ino() == *ino => {}
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            return Err(t("beri Sapu izin Full Disk Access agar bisa membuka Tempat Sampah", "give Sapu Full Disk Access so it can open the Trash").into());
        }
        _ => return Err(gone()),
    }
    if e.path.symlink_metadata().is_ok() {
        return Err(t("sudah ada berkas lain di tempat asalnya", "something else is in its old place now").into());
    }
    let parent = e.path.parent().ok_or_else(gone)?;
    fs::create_dir_all(parent).and_then(|_| fs::rename(from, &e.path)).map_err(|e| tf!("tidak bisa dikembalikan: {e}", "could not be put back: {e}"))?;
    let _ = append(env, &format!("{}\t{RESTORED}\t{}\t{}\t{ino}\t{}", crate::settings::now(), e.path.display(), e.size, from.display()));
    Ok(())
}
