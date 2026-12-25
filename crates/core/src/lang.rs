//! Every text is written in both languages at the place it is used, so none can lack a translation.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Relaxed)
}

pub fn set_english(on: bool) {
    ENGLISH.store(on, Relaxed);
}

/// Picks the Indonesian or the English text.
pub fn t(id: &'static str, en: &'static str) -> &'static str {
    if english() { en } else { id }
}

/// Like `format!`, with an Indonesian and an English template that take the same arguments.
#[macro_export]
macro_rules! tf {
    ($id:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(, $arg)*) } else { format!($id $(, $arg)*) }
    };
}

/// True unless the system's first language is Indonesian.
pub fn system_prefers_english() -> bool {
    let first = if cfg!(target_os = "macos") {
        // Prints a list such as `( "id-ID", "en-US" )`.
        crate::performance::run("/usr/bin/defaults", &["read", "-g", "AppleLanguages"]).unwrap_or_default()
            .split('"').nth(1).unwrap_or_default().to_owned()
    } else {
        std::env::var("LANG").unwrap_or_default()
    };
    // Older systems use the code `in` for Indonesian.
    !["id", "in"].contains(&first.split(['-', '_', '.']).next().unwrap_or_default())
}
