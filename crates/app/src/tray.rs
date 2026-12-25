//! Menu bar item. macOS only; elsewhere the app behaves as a plain window.

use eframe::egui::Rect;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    /// The icon was clicked: where it is, and the screen it is on, in points from the top left of the main screen.
    Panel { icon: Rect, screen: Rect },
    Open,
    Quit,
}

#[cfg(not(target_os = "macos"))]
pub use stand_in::Tray;

/// Lets the panel and the hide/open/quit behaviour be exercised on a development machine that is not a Mac:
/// lines reading `panel`, `open` or `quit` written to the pipe named by `SAPU_TRAY_PIPE` act as clicks.
#[cfg(not(target_os = "macos"))]
mod stand_in {
    use super::Action;
    use eframe::egui::{self, Rect, pos2, vec2};
    use std::io::BufRead;
    use std::sync::mpsc::{Receiver, channel};

    pub struct Tray(Receiver<Action>);

    impl Tray {
        pub fn new(ctx: &egui::Context) -> Option<Tray> {
            let pipe = std::env::var_os("SAPU_TRAY_PIPE")?;
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                while let Ok(f) = std::fs::File::open(&pipe) {
                    for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
                        let _ = tx.send(match line.as_str() {
                            "quit" => Action::Quit,
                            "panel" => Action::Panel { icon: Rect::from_min_size(pos2(1200.0, 0.0), vec2(30.0, 24.0)), screen: Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0)) },
                            _ => Action::Open,
                        });
                        ctx.request_repaint();
                    }
                }
            });
            Some(Tray(rx))
        }
        pub fn update(&self, _: &sapu_core::monitor::Snapshot, _: bool) {}
        pub fn actions(&self) -> Vec<Action> {
            self.0.try_iter().collect()
        }
        pub fn place(&self) -> Option<Action> {
            None
        }
    }
}

/// Asks an app to quit as its own menu would, so it can still offer to save.
pub fn quit_app(pid: u32) -> bool {
    #[cfg(target_os = "macos")]
    return objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32).is_some_and(|a| a.terminate());
    #[cfg(not(target_os = "macos"))]
    { let _ = pid; false }
}

/// Whether macOS opened the app because it is a login item. Only known while the app is starting.
pub fn opened_at_login() -> bool {
    #[cfg(target_os = "macos")]
    return mac::opened_at_login();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Shows or hides the Dock icon.
pub fn in_dock(on: bool) {
    #[cfg(target_os = "macos")]
    mac::in_dock(on);
    #[cfg(not(target_os = "macos"))]
    let _ = on;
}

#[cfg(target_os = "macos")]
pub use mac::{Tray, dress, frame};

#[cfg(target_os = "macos")]
mod mac {
    use super::Action;
    use eframe::egui::{self, Rect, pos2, vec2};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AnyThread, DefinedClass, class, define_class, msg_send, sel};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSPopUpMenuWindowLevel, NSScreen, NSWindowCollectionBehavior};
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
    use sapu_core::lang::t;
    use sapu_core::monitor;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Tray {
        icon: TrayIcon,
        /// Kept to follow a change of language.
        commands: [MenuItem; 2],
        actions: Receiver<Action>,
        /// macOS does not keep it alive itself.
        _reopen: Retained<Reopen>,
    }

    const fn code(s: &[u8; 4]) -> u32 { u32::from_be_bytes(*s) }

    define_class!(
        /// Hears when a running Sapu is opened again, from the Dock or Applications. The window library ignores
        /// that, which would leave a hidden window hidden.
        #[unsafe(super(NSObject))]
        #[name = "SapuReopen"]
        #[ivars = Box<dyn Fn()>]
        struct Reopen;

        impl Reopen {
            #[unsafe(method(reopen:reply:))]
            fn reopen(&self, _event: &AnyObject, _reply: &AnyObject) {
                (self.ivars())()
            }
        }
    );

    impl Reopen {
        fn listen(then: impl Fn() + 'static) -> Retained<Reopen> {
            let this = Reopen::alloc().set_ivars(Box::new(then));
            let this: Retained<Reopen> = unsafe { msg_send![super(this), init] };
            unsafe {
                let events: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
                let _: () = msg_send![&events, setEventHandler: &*this, andSelector: sel!(reopen:reply:), forEventClass: code(b"aevt"), andEventID: code(b"rapp")];
            }
            this
        }
    }

    pub fn opened_at_login() -> bool {
        unsafe {
            let events: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let event: Option<Retained<AnyObject>> = msg_send![&events, currentAppleEvent];
            let Some(event) = event else { return false };
            let why: Option<Retained<AnyObject>> = msg_send![&event, paramDescriptorForKeyword: code(b"prdt")];
            why.is_some_and(|d| {
                let v: u32 = msg_send![&d, enumCodeValue];
                v == code(b"lgit")
            })
        }
    }

    pub fn in_dock(on: bool) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let (app, want) = (NSApplication::sharedApplication(mtm), if on { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory });
        if app.activationPolicy() != want {
            app.setActivationPolicy(want);
        }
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

    /// Turns the icon's place, given in pixels of its own screen, into points, and finds that screen.
    fn locate(icon: tray_icon::Rect) -> Option<Action> {
        let screens = NSScreen::screens(MainThreadMarker::new()?);
        // macOS measures from the bottom of the first screen.
        let height = screens.iter().next()?.frame().size.height;
        let mut all = screens.iter().map(|s| {
            let (f, k) = (s.frame(), s.backingScaleFactor());
            let screen = Rect::from_min_size(pos2(f.origin.x as f32, (height - f.origin.y - f.size.height) as f32), vec2(f.size.width as f32, f.size.height as f32));
            let icon = Rect::from_min_size(pos2((icon.position.x / k) as f32, (icon.position.y / k) as f32), vec2((icon.size.width as f64 / k) as f32, (icon.size.height as f64 / k) as f32));
            Action::Panel { icon, screen }
        }).collect::<Vec<_>>();
        let at = all.iter().position(|a| matches!(a, Action::Panel { icon, screen } if screen.contains(icon.center()))).unwrap_or(0);
        Some(all.swap_remove(at))
    }

    /// Lets a panel appear on the space in use, also over full-screen apps and the Dock, and gives it a
    /// shadow that follows its round corners. Also puts it exactly at `want`: macOS lowers a new window by
    /// the height of a title bar and cuts it off above the Dock, and later sizes would have to wait for the
    /// main window, which may be hidden.
    pub fn dress(title: &str, want: Rect) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        for w in NSApplication::sharedApplication(mtm).windows().iter().filter(|w| w.title().to_string() == title) {
            let behavior = NSWindowCollectionBehavior::MoveToActiveSpace | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle;
            if w.collectionBehavior() != behavior {
                w.setCollectionBehavior(behavior);
                w.setHasShadow(true);
                w.setLevel(NSPopUpMenuWindowLevel);
            }
            if let Some(main) = NSScreen::screens(mtm).iter().next()
                && frame(title).is_none_or(|f| (f.min - want.min).length() > 0.5 || (f.max - want.max).length() > 0.5)
            {
                let origin = NSPoint::new(want.left() as f64, main.frame().size.height - want.bottom() as f64);
                w.setFrame_display(NSRect::new(origin, NSSize::new(want.width() as f64, want.height() as f64)), false);
            }
            w.invalidateShadow();
        }
    }

    /// Where the window with this title is, in points from the top left of the main screen.
    pub fn frame(title: &str) -> Option<Rect> {
        let mtm = MainThreadMarker::new()?;
        let height = NSScreen::screens(mtm).iter().next()?.frame().size.height;
        let f = NSApplication::sharedApplication(mtm).windows().iter().find(|w| w.title().to_string() == title)?.frame();
        Some(Rect::from_min_size(pos2(f.origin.x as f32, (height - f.origin.y - f.size.height) as f32), vec2(f.size.width as f32, f.size.height as f32)))
    }

    impl Tray {
        /// Must run on the main thread with the event loop already started.
        pub fn new(ctx: &egui::Context) -> Option<Tray> {
            // A plain menu stays on the secondary click, where macOS users look for one.
            let (open, quit) = (MenuItem::new("Sapu", true, None), MenuItem::new("…", true, None));
            let menu = Menu::new();
            menu.append(&open).ok()?;
            menu.append(&quit).ok()?;
            let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_icon_templated(broom()?)
                .with_tooltip("Sapu").build().ok()?;

            let (tx, actions) = channel();
            let commands = [open.clone(), quit.clone()];
            let (open, quit) = (open.id().clone(), quit.id().clone());
            let (menu_tx, menu_ctx) = (tx.clone(), ctx.clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                let action = if e.id == open { Action::Open } else if e.id == quit { Action::Quit } else { return };
                let _ = menu_tx.send(action);
                menu_ctx.request_repaint();
            })));
            let (open_tx, open_ctx) = (tx.clone(), ctx.clone());
            let reopen = Reopen::listen(move || {
                let _ = open_tx.send(Action::Open);
                open_ctx.request_repaint();
            });
            let ctx = ctx.clone();
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                if let TrayIconEvent::Click { rect, button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e && let Some(a) = locate(rect) {
                    let _ = tx.send(a);
                    ctx.request_repaint();
                }
            }));
            let tray = Tray { icon, commands, actions, _reopen: reopen };
            tray.name_commands();
            Some(tray)
        }

        fn name_commands(&self) {
            self.commands[0].set_text(t("Buka Sapu", "Open Sapu"));
            self.commands[1].set_text(t("Keluar", "Quit"));
        }

        pub fn update(&self, s: &monitor::Snapshot, percent: bool) {
            self.name_commands();
            self.icon.set_title(percent.then(|| format!("{:.0}%", s.cpu)));
        }

        pub fn actions(&self) -> Vec<Action> {
            self.actions.try_iter().collect()
        }

        /// What a click on the icon would send.
        pub fn place(&self) -> Option<Action> {
            locate(self.icon.rect()?)
        }
    }
}
