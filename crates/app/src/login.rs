//! Opening Sapu at login. macOS 13 and later keep a list of login items that apps can join; before that a
//! LaunchAgent in the user's own Library does the same.

use sapu_core::Env;
use std::path::{Path, PathBuf};

/// Its presence means the default has been applied once, so a later choice is never overruled.
const DECIDED_FILE: &str = "Application Support/Sapu/login";
const AGENT: &str = "LaunchAgents/id.sapu.app.plist";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    On,
    Off,
    /// Turned off in System Settings, and only that can turn it on again.
    Blocked,
}

pub fn state(env: &Env) -> State {
    #[cfg(target_os = "macos")]
    if let Some(s) = service::get(env) {
        return service::state(&s);
    }
    if env.lib(AGENT).exists() { State::On } else { State::Off }
}

pub fn set(env: &Env, on: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if let Some(s) = service::get(env) {
        service::set(&s, on)?;
        return decided(env);
    }
    let file = env.lib(AGENT);
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        write(&file, &agent(&exe))?;
    } else if file.exists() {
        std::fs::remove_file(&file).map_err(|e| e.to_string())?;
    }
    decided(env)
}

/// Turns it on the first time Sapu runs from an Applications folder. Copies run from elsewhere, such as the
/// Downloads folder, are left alone since they are likely to move.
pub fn apply_default(env: &Env) {
    let Ok(exe) = std::env::current_exe() else { return };
    if installed(env, &exe) && !env.lib(DECIDED_FILE).exists() && state(env) == State::Off {
        let _ = set(env, true);
    }
}

fn installed(env: &Env, exe: &Path) -> bool {
    [env.sys("/Applications"), env.home.join("Applications")].iter().any(|d| exe.starts_with(d))
}

fn decided(env: &Env) -> Result<(), String> {
    write(&env.lib(DECIDED_FILE), "")
}

fn write(file: &PathBuf, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(file, text)).map_err(|e| e.to_string())
}

fn agent(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>id.sapu.app</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>--at-login</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict></plist>
"#)
}

/// Shows the list of login items in System Settings.
pub fn open_settings() {
    let _ = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension").status();
}

#[cfg(target_os = "macos")]
mod service {
    use super::State;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSError;
    use sapu_core::Env;

    #[link(name = "ServiceManagement", kind = "framework")]
    unsafe extern "C" {}

    /// `None` before macOS 13, and for a fake Mac, which must not touch the real list.
    pub fn get(env: &Env) -> Option<Retained<AnyObject>> {
        let class = AnyClass::get(c"SMAppService").filter(|_| env.is_real())?;
        unsafe { msg_send![class, mainAppService] }
    }

    pub fn state(s: &AnyObject) -> State {
        let status: isize = unsafe { msg_send![s, status] };
        match status {
            1 => State::On,
            2 => State::Blocked,
            _ => State::Off,
        }
    }

    pub fn set(s: &AnyObject, on: bool) -> Result<(), String> {
        let r: Result<(), Retained<NSError>> = match (state(s), on) {
            (State::On, true) | (State::Off, false) => return Ok(()),
            (_, true) => unsafe { msg_send![s, registerAndReturnError: _] },
            (_, false) => unsafe { msg_send![s, unregisterAndReturnError: _] },
        };
        r.map_err(|e| e.localizedDescription().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_and_only_installed_copies_start_at_login() {
        let env = Env::fake(std::env::temp_dir().join(format!("sapu-login-{}", std::process::id())));
        assert_eq!(state(&env), State::Off);
        // The test binary is not in Applications.
        apply_default(&env);
        assert_eq!(state(&env), State::Off);
        assert!(installed(&env, &env.sys("/Applications/Sapu.app/Contents/MacOS/Sapu")));
        assert!(!installed(&env, &env.home.join("Downloads/Sapu.app/Contents/MacOS/Sapu")));

        set(&env, true).unwrap();
        assert_eq!(state(&env), State::On);
        assert!(std::fs::read_to_string(env.lib(AGENT)).unwrap().contains("<string>--at-login</string>"));
        set(&env, false).unwrap();
        assert_eq!(state(&env), State::Off);
        assert!(env.lib(DECIDED_FILE).exists());
        std::fs::remove_dir_all(&env.root).unwrap();
    }

    #[test]
    fn odd_paths_stay_valid_xml() {
        assert!(agent(Path::new("/A & B/<x>")).contains("<string>/A &amp; B/&lt;x></string>"));
    }
}
