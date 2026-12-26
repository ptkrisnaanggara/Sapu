//! What the user told Sapu never to touch. Kept as a plain list of paths, one per line, so that nothing
//! short of losing the file can make Sapu forget it.

use crate::lang::t;
use crate::{Env, Group, apps};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FILE: &str = "Application Support/Sapu/kecuali";

#[derive(Debug, Default)]
pub struct Rules {
    /// As chosen, for display.
    pub list: Vec<PathBuf>,
    /// In lower case, since the default macOS volume ignores case. Includes folders named after chosen apps.
    paths: Vec<PathBuf>,
    /// Bundle ids of chosen apps, whose files in the Library stay as well.
    ids: Vec<String>,
    /// The list exists but cannot be read, so anything could be on it.
    unreadable: bool,
}

/// The form paths are compared in. macOS takes upper and lower case, and the two ways Unicode has to write
/// an accented letter, for the same name.
fn lower(p: &Path) -> PathBuf {
    let s = p.to_string_lossy().to_lowercase();
    #[cfg(target_os = "macos")]
    if !s.is_ascii() {
        return objc2_foundation::NSString::from_str(&s).decomposedStringWithCanonicalMapping().to_string().into();
    }
    s.into()
}

impl Rules {
    pub fn load(env: &Env) -> Rules {
        match std::fs::read_to_string(env.lib(FILE)) {
            Ok(text) => Rules::of(env, text.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()),
            Err(e) => Rules { unreadable: e.kind() != ErrorKind::NotFound, ..Default::default() },
        }
    }

    fn of(env: &Env, list: Vec<PathBuf>) -> Rules {
        let mut r = Rules { paths: list.iter().map(|p| lower(p)).collect(), ..Default::default() };
        for p in list.iter().filter(|p| crate::fsutil::ext(p) == "app") {
            // Works for an app that is gone, too: its name is in the path.
            let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            for dir in ["Application Support", "Caches", "Logs"] {
                // "Google Chrome" keeps its files in `Google/Chrome`.
                for n in [name.clone(), name.replacen(' ', "/", 1)] {
                    r.paths.push(lower(&env.lib(dir).join(n)));
                }
            }
            r.ids.extend(apps::read_app(p).map(|a| a.id).filter(|id| !id.is_empty()));
        }
        r.list = list;
        r
    }

    /// Whether removing `path` would take away something on the list: the thing itself, something inside it,
    /// or a folder around it.
    pub fn keeps(&self, env: &Env, path: &Path) -> bool {
        let p = lower(path);
        self.unreadable
            || self.paths.iter().any(|x| p.starts_with(x) || x.starts_with(&p))
            || !self.ids.is_empty() && path.strip_prefix(env.home.join("Library")).is_ok_and(|rel| {
                rel.components().any(|c| {
                    let n = c.as_os_str().to_string_lossy();
                    // Shared folders are called TEAMID.id or group.id.
                    let shared = n.split_once('.').map(|x| x.1).unwrap_or_default();
                    self.ids.iter().any(|id| apps::belongs(&n, id) || shared.eq_ignore_ascii_case(id))
                })
            })
    }

    /// Leaves out what may not be touched, so it is not even offered.
    pub fn filter(&self, env: &Env, groups: &mut Vec<Group>) {
        // Then everything would vanish without a word; being refused later at least says why.
        if self.unreadable {
            return;
        }
        for g in groups.iter_mut() {
            g.items.retain(|i| !self.keeps(env, &i.path));
        }
        groups.retain(|g| g.items.len() > g.keep_one as usize);
    }
}

/// Adds or removes one path and returns the environment with the new list.
pub fn change(env: &Env, path: &Path, keep: bool) -> Result<Env, String> {
    let old = Rules::load(env);
    if old.unreadable {
        return Err(t("daftar pengecualian tidak dapat dibaca", "the list of exceptions cannot be read").into());
    }
    let mut list = old.list;
    if keep {
        // Only the parent, so that a link stands for itself.
        let real = path.parent().and_then(|p| Some(p.canonicalize().ok()?.join(path.file_name()?)))
            .filter(|p| p.symlink_metadata().is_ok()).ok_or_else(|| t("berkas atau folder tidak ditemukan", "file or folder not found").to_owned())?;
        if real.to_str().is_none_or(|s| s.contains(['\n', '\r'])) {
            return Err(t("nama ini tidak bisa disimpan", "this name cannot be stored").into());
        }
        if !list.iter().any(|p| lower(p) == lower(&real)) {
            list.push(real);
            list.sort();
        }
    } else {
        list.retain(|p| lower(p) != lower(path));
    }
    let text: String = list.iter().map(|p| format!("{}\n", p.display())).collect();
    crate::settings::write(&env.lib(FILE), &text)?;
    Ok(Env { rules: Arc::new(Rules::of(env, list)), ..env.clone() })
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn accents_match_however_they_are_written() {
        assert_eq!(lower(Path::new("/a/Caf\u{e9}")), lower(Path::new("/a/cafe\u{301}")));
        assert_ne!(lower(Path::new("/a/Caf\u{e9}")), lower(Path::new("/a/cafe")));
    }
}
