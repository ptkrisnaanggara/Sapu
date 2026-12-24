//! Menu bar item. macOS only; elsewhere the app behaves as a plain window.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Open,
    Quit,
}

#[cfg(not(target_os = "macos"))]
pub use stand_in::Tray;

/// Lets the hide/open/quit behaviour be exercised on a development machine that is not a Mac:
/// lines reading `open` or `quit` written to the pipe named by `SAPU_TRAY_PIPE` act as menu clicks.
#[cfg(not(target_os = "macos"))]
mod stand_in {
    use super::Action;
    use std::io::BufRead;
    use std::sync::mpsc::{Receiver, channel};

    pub struct Tray(Receiver<Action>);

    impl Tray {
        pub fn new(ctx: &eframe::egui::Context) -> Option<Tray> {
            let pipe = std::env::var_os("SAPU_TRAY_PIPE")?;
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                while let Ok(f) = std::fs::File::open(&pipe) {
                    for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
                        let _ = tx.send(if line == "quit" { Action::Quit } else { Action::Open });
                        ctx.request_repaint();
                    }
                }
            });
            Some(Tray(rx))
        }
        pub fn update(&self, _: &sapu_core::monitor::Snapshot) {}
        pub fn actions(&self) -> Vec<Action> {
            self.0.try_iter().collect()
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::Tray;

#[cfg(target_os = "macos")]
mod mac {
    use super::Action;
    use eframe::egui;
    use sapu_core::{human, monitor};
    use std::sync::mpsc::{Receiver, channel};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    pub struct Tray {
        icon: TrayIcon,
        lines: [MenuItem; 5],
        actions: Receiver<Action>,
    }

    /// A small broom, black on transparent so macOS can tint it for light and dark menu bars.
    fn broom() -> Option<Icon> {
        const N: usize = 36;
        let mut px = vec![0u8; N * N * 4];
        for y in 0..N {
            for x in 0..N {
                let (dx, y) = ((x as f32 - 17.5).abs(), y as f32);
                let handle = (3.0..18.0).contains(&y) && dx < 2.0;
                let head = (19.0..33.0).contains(&y) && dx < 4.5 + (y - 19.0) * 0.6;
                let gap = y > 25.0 && ((dx - 5.0).abs() < 0.8);
                if handle || head && !gap {
                    px[(y as usize * N + x) * 4 + 3] = 255;
                }
            }
        }
        Icon::from_rgba(px, N as u32, N as u32).ok()
    }

    impl Tray {
        /// Must run on the main thread with the event loop already started.
        pub fn new(ctx: &egui::Context) -> Option<Tray> {
            let info = || MenuItem::new("…", false, None);
            let lines = [info(), info(), info(), info(), info()];
            let open = MenuItem::new("Buka Sapu", true, None);
            let quit = MenuItem::new("Keluar", true, None);
            let menu = Menu::new();
            for l in &lines {
                menu.append(l).ok()?;
            }
            menu.append(&PredefinedMenuItem::separator()).ok()?;
            menu.append(&open).ok()?;
            menu.append(&quit).ok()?;
            let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon_templated(broom()?)
                .with_tooltip("Sapu").build().ok()?;

            let (tx, actions) = channel();
            let (open, quit, ctx) = (open.id().clone(), quit.id().clone(), ctx.clone());
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let action = if e.id == open { Action::Open } else if e.id == quit { Action::Quit } else { return };
                let _ = tx.send(action);
                ctx.request_repaint();
            })));
            Some(Tray { icon, lines, actions })
        }

        pub fn update(&self, s: &monitor::Snapshot) {
            let ram = s.mem_used as f32 / s.mem_total.max(1) as f32 * 100.0;
            self.icon.set_title(Some(format!("{:.0}%", s.cpu)));
            self.lines[0].set_text(format!("CPU: {:.0}%", s.cpu));
            self.lines[1].set_text(format!("RAM: {ram:.0}% ({} dari {})", human(s.mem_used), human(s.mem_total)));
            self.lines[2].set_text(format!("Disk: {} tersisa", human(s.disk_free)));
            self.lines[3].set_text(match &s.battery {
                Some(b) => format!("Baterai: {}%{}", b.percent, if b.charging { ", terhubung ke daya" } else { "" }),
                None => format!("Jaringan: ↓ {}/dtk  ↑ {}/dtk", human(s.rx_per_s), human(s.tx_per_s)),
            });
            let problems: Vec<_> = monitor::health(s).into_iter().map(|p| p.1).collect();
            self.lines[4].set_text(if problems.is_empty() { "Tidak ada masalah".to_owned() } else { format!("⚠ {}", problems.join("; ")) });
        }

        pub fn actions(&self) -> Vec<Action> {
            self.actions.try_iter().collect()
        }
    }
}
