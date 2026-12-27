use crate::lang::t;
use crate::fsutil::{allocated, name};
use crate::{Progress, fsutil};
use rayon::prelude::*;
use serde::Serialize;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Shows everything on the Data volume a second time, so it is skipped when scanning `/`.
const DATA_VOLUME: &str = "/System/Volumes/Data";

/// Entries kept per folder; the rest is summed so huge trees stay small in memory.
const KEEP: usize = 60;

#[derive(Debug, Serialize)]
pub struct Node {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
    /// Largest first.
    pub children: Vec<Node>,
    /// Count and size of entries left out of `children`.
    pub other: (usize, u64),
    /// Folder could not be read, usually for lack of Full Disk Access.
    pub denied: bool,
}

pub fn scan(root: &Path, p: &Progress) -> Option<Node> {
    p.set_stage(t("Memetakan ruang disk", "Mapping disk space"));
    let m = fs::symlink_metadata(root).ok()?;
    let mut devs = vec![m.dev()];
    // macOS splits the startup disk in two: /Users, /Applications and others appear below `/`
    // but live on the Data volume.
    if root == Path::new("/") && let Ok(data) = fs::metadata(DATA_VOLUME) {
        devs.push(data.dev());
    }
    Some(visit(root.to_owned(), &m, &devs, p))
}

fn visit(path: PathBuf, m: &fs::Metadata, devs: &[u64], p: &Progress) -> Node {
    p.tick();
    let mut node = Node {
        name: name(&path), path, size: 0, is_dir: m.is_dir(), children: vec![], other: (0, 0), denied: false,
    };
    if !m.is_dir() {
        // A hard-linked file is shared out over its names rather than counted repeatedly.
        node.size = allocated(m) / m.nlink().max(1);
        return node;
    }
    if !devs.contains(&m.dev()) || (devs.len() > 1 && node.path == Path::new(DATA_VOLUME)) || fsutil::is_remote_dir(m) || p.cancelled() {
        return node;
    }
    match fs::read_dir(&node.path) {
        Err(_) => node.denied = true,
        Ok(rd) => {
            let entries: Vec<_> = rd.flatten().filter_map(|e| Some((e.path(), e.metadata().ok()?))).collect();
            node.children = entries.into_par_iter().map(|(c, m)| visit(c, &m, devs, p)).collect();
        }
    }
    node.size = node.children.iter().map(|c| c.size).sum();
    node.children.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    if node.children.len() > KEEP {
        let rest = node.children.split_off(KEEP);
        node.other = (rest.len(), rest.iter().map(|c| c.size).sum());
    }
    if fsutil::is_package(&node.path) {
        node.children.clear();
    }
    node
}

/// Child indices leading from `root` towards `path`, as deep as the tree still goes.
pub fn locate(root: &Node, path: &Path) -> Vec<usize> {
    let (mut node, mut out) = (root, vec![]);
    while let Some(i) = node.children.iter().position(|c| path.starts_with(&c.path)) {
        out.push(i);
        node = &node.children[i];
    }
    out
}

/// Takes a removed entry out of the tree and updates the sizes above it.
pub fn detach(node: &mut Node, path: &Path) -> u64 {
    let Some(i) = node.children.iter().position(|c| path.starts_with(&c.path)) else { return 0 };
    let freed = if node.children[i].path == path {
        node.children.remove(i).size
    } else {
        detach(&mut node.children[i], path)
    };
    node.size -= freed.min(node.size);
    node.children.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    freed
}
