//! Whether there is a newer Sapu. Only looks: the installer is downloaded in the browser as the first time.

use crate::lang::t;
use std::process::Command;

pub const LATEST: &str = "https://github.com/ptkrisnaanggara/Sapu/releases/latest";

/// The newest published version, such as "0.2.0". GitHub answers with a redirect to it.
pub fn latest() -> Result<String, String> {
    let out = Command::new("/usr/bin/curl")
        .args(["-sS", "-o", "/dev/null", "-w", "%{redirect_url}", "--proto", "=https", "--max-time", "15", "--", LATEST])
        .output().map_err(|e| e.to_string())?;
    parse(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| t("GitHub tidak menjawab. Periksa sambungan internet Anda.", "GitHub did not answer. Check your internet connection.").into())
}

pub fn parse(address: &str) -> Option<String> {
    let v = address.trim().split_once("/releases/tag/v")?.1;
    (v.starts_with(|c: char| c.is_ascii_digit()) && v.len() < 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| v.to_owned())
}
