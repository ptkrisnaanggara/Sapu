//! Updates for what was installed with Homebrew, done by Homebrew itself.

use crate::lang::t;
use crate::performance::require_mac;
use crate::Env;
use serde::Deserialize;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub current: String,
    pub latest: String,
    /// An app rather than a command-line tool.
    pub cask: bool,
}

/// `None` where Homebrew is not installed. Apple Silicon and Intel use different folders.
pub fn installed(env: &Env) -> Option<&'static str> {
    ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"].into_iter().find(|p| env.is_real() && cfg!(target_os = "macos") && Path::new(p).exists())
}

fn brew(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args)
        .env("HOMEBREW_NO_ENV_HINTS", "1").env("HOMEBREW_NO_ASK", "1").env("HOMEBREW_NO_COLOR", "1")
        // It asks for a password on a terminal, which there is none of here.
        .env("NONINTERACTIVE", "1")
        .output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    // The reason is at the end, after pages of progress.
    Err(lines[lines.len().saturating_sub(3)..].join(" "))
}

pub fn outdated(env: &Env) -> Result<Vec<Package>, String> {
    let Some(program) = installed(env) else { return Ok(vec![]) };
    brew(program, &["update", "--quiet"])?;
    parse(&brew(program, &["outdated", "--json=v2"])?).ok_or_else(|| t("jawaban Homebrew tidak terbaca", "Homebrew's answer could not be read").into())
}

pub fn parse(json: &str) -> Option<Vec<Package>> {
    #[derive(Deserialize)]
    struct Outdated { formulae: Vec<Entry>, casks: Vec<Entry> }
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        installed_versions: Vec<String>,
        current_version: String,
        #[serde(default)]
        pinned: bool,
    }
    // Homebrew may print notes before the data.
    let all: Outdated = serde_json::from_str(&json[json.find('{')?..]).ok()?;
    let read = |v: Vec<Entry>, cask| v.into_iter().filter(|e| !e.pinned && valid(&e.name))
        .map(move |e| Package { name: e.name, current: e.installed_versions.last().cloned().unwrap_or_default(), latest: e.current_version, cask });
    Some(read(all.casks, true).chain(read(all.formulae, false)).collect())
}

/// Names become arguments, so they must not look like options.
fn valid(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "@+-_./".contains(c))
}

pub fn upgrade(env: &Env, p: &Package) -> Result<(), String> {
    require_mac(env)?;
    let program = installed(env).ok_or(t("Homebrew tidak ditemukan", "Homebrew was not found"))?;
    if !valid(&p.name) {
        return Err(t("nama paket tidak valid", "invalid package name").into());
    }
    let kind = if p.cask { "--cask" } else { "--formula" };
    brew(program, &["upgrade", kind, &p.name]).map(|_| ())
        .map_err(|e| crate::tf!("{e} Coba di Terminal: brew upgrade {kind} {}", "{e} Try in Terminal: brew upgrade {kind} {}", p.name))
}
