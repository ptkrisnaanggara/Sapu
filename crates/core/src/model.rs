use serde::Serialize;
use std::path::{Path, PathBuf};
use crate::rules::Rules;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Where to look for files. Overridable so tests and the demo can use a fake Mac.
#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    /// Prefix for system locations such as `/Applications`. `/` on a real Mac.
    pub root: PathBuf,
    /// What must never be touched.
    pub rules: Arc<Rules>,
}

impl Env {
    /// `SAPU_ROOT=/fake` uses `/fake/Users/demo` as home and `/fake` as the system root.
    pub fn detect() -> Option<Env> {
        if let Some(root) = std::env::var_os("SAPU_ROOT") {
            return std::path::absolute(root).ok().map(|r| Env::fake(r).with_rules());
        }
        let home = PathBuf::from(std::env::var_os("HOME")?);
        home.is_absolute().then(|| Env { home, root: "/".into(), rules: Default::default() }.with_rules())
    }

    fn with_rules(self) -> Env {
        Env { rules: Arc::new(Rules::load(&self)), ..self }
    }

    pub fn fake(root: PathBuf) -> Env {
        Env { home: root.join("Users/demo"), root, rules: Default::default() }
    }

    /// True when looking at the actual system rather than a fake root.
    pub fn is_real(&self) -> bool {
        self.root == Path::new("/")
    }

    pub fn sys(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    pub fn lib(&self, path: &str) -> PathBuf {
        self.home.join("Library").join(path)
    }

    /// Display form with the home directory shortened to `~`.
    pub fn pretty(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Safety {
    /// Regenerated automatically; selected by default.
    Safe,
    /// The user has to decide; never selected by default.
    Review,
}

/// How a group's items are removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Removal {
    Trash,
    /// Only for things already in the Trash.
    Permanent,
    /// System-wide caches: deleted for good, after macOS asks for an admin password.
    Admin,
    /// Files in iCloud: only the copy on this Mac goes.
    Offload,
    /// Informational; cannot be removed from here.
    ReadOnly,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub path: PathBuf,
    pub size: u64,
    pub label: String,
    pub note: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Group {
    pub title: String,
    pub detail: String,
    pub safety: Safety,
    pub removal: Removal,
    /// Items are copies of one another: at least one must survive.
    pub keep_one: bool,
    /// Items must still be byte-identical to a survivor when removed.
    pub identical: bool,
    /// Process name that must not be running while cleaning.
    pub requires_closed: Option<&'static str>,
    /// Hand-picked by the user rather than found by a scanner: stricter rules apply.
    pub manual: bool,
    /// The groups after this one belong to it: if anything chosen here has to stay, they stay as well.
    pub leads: bool,
    pub items: Vec<Item>,
}

impl Group {
    pub fn new(title: impl Into<String>, detail: impl Into<String>, safety: Safety) -> Group {
        Group {
            title: title.into(),
            detail: detail.into(),
            safety,
            removal: Removal::Trash,
            keep_one: false,
            identical: false,
            requires_closed: None,
            manual: false,
            leads: false,
            items: vec![],
        }
    }

    pub fn push(&mut self, path: PathBuf, size: u64, note: impl Into<String>) {
        let label = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let selected = self.safety == Safety::Safe;
        self.items.push(Item { path, size, label, note: note.into(), selected });
    }

    pub fn total(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum()
    }

    /// What could be freed at most, given that one copy may have to stay.
    pub fn reclaimable(&self) -> u64 {
        let kept = if self.keep_one { self.items.first().map_or(0, |i| i.size) } else { 0 };
        self.total() - kept
    }

    pub fn selected(&self) -> u64 {
        self.items.iter().filter(|i| i.selected).map(|i| i.size).sum()
    }
}

/// Shared between a scan and whoever is watching it.
#[derive(Default)]
pub struct Progress {
    cancel: AtomicBool,
    files: AtomicU64,
    stage: Mutex<String>,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    pub fn tick(&self) {
        self.files.fetch_add(1, Relaxed);
    }
    pub fn files(&self) -> u64 {
        self.files.load(Relaxed)
    }
    pub fn set_stage(&self, s: &str) {
        *self.stage.lock().unwrap() = s.to_owned();
    }
    pub fn stage(&self) -> String {
        self.stage.lock().unwrap().clone()
    }
}

/// Decimal units, matching Finder.
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut u) = (bytes as f64, 0);
    while v >= 999.5 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u == 0 || v >= 100.0 { format!("{v:.0} {}", UNITS[u]) } else { format!("{v:.1} {}", UNITS[u]) }
}
