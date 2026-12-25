//! Which language to start in: `SAPU_LANG`, then the choice made in the app, then the system's.

use sapu_core::{Env, lang};

const FILE: &str = "Application Support/Sapu/bahasa";

pub fn start(env: &Env) {
    let chosen = std::env::var("SAPU_LANG").ok().or_else(|| std::fs::read_to_string(env.lib(FILE)).ok());
    lang::set_english(match chosen.as_deref().map(str::trim) {
        Some("en") => true,
        Some("id") => false,
        _ => lang::system_prefers_english(),
    });
}

pub fn remember(env: &Env, english: bool) {
    let file = env.lib(FILE);
    // Forgetting the choice at the next start is the worst that can happen here.
    let _ = std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(file, if english { "en" } else { "id" }));
}
