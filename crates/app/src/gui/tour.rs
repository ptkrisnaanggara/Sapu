//! Visits every page and saves pictures of it, for the documentation and to prove on CI that the window
//! really draws. Runs with `SAPU_TOUR=<folder>`, only on a fake Mac, and never removes anything.

use super::menu::Tab;
use super::*;
use std::time::Instant;

const SETTLE: Duration = Duration::from_millis(1700);

/// The panel in its own window, photographed by macOS since the app cannot see it as a whole.
const REAL: &str = "menu-asli";

type Step = (&'static str, fn(&mut Sapu));

const STEPS: &[Step] = &[
    ("mulai", |_| {}),
    ("perawatan", |s| s.act(Act::Care)),
    ("konfirmasi", |s| s.act(Act::Confirm(Target::Modules(vec![Module::Junk, Module::Ai])))),
    ("pembersihan", |s| (s.confirm, s.view) = (None, View::Cleanup)),
    ("perlindungan", |s| s.view = View::Protection),
    ("performa", |s| s.view = View::Performance),
    ("aplikasi", |s| { s.view = View::Apps; s.act(Act::Apps) }),
    ("berkas", |s| s.view = View::Clutter),
    ("duplikat", |s| s.clutter = Module::Duplicates),
    ("gambar", |s| s.clutter = Module::Similar),
    ("proyek", |s| { (s.view, s.clutter) = (View::Clutter, Module::Projects); s.act(Act::Scan(vec![Module::Projects])) }),
    ("ai", |s| { s.found.remove(&Module::Ai); s.view = View::Cleanup; s.cleanup = Module::Ai }),
    ("lampiran", |s| s.cleanup = Module::Mail),
    ("peta-awal", |s| s.view = View::Lens),
    ("peta", |s| s.act(Act::Home)),
    ("riwayat-ruang", |s| s.lens_tab = LensTab::Trend),
    ("cloud", |s| { s.view = View::Cloud; s.act(Act::Cloud) }),
    ("lepas", |s| { s.offload[0].items[0].selected = true; s.act(Act::Confirm(Target::Cloud)) }),
    ("kondisi", |s| (s.confirm, s.view) = (None, View::Status)),
    ("pengaturan", |s| s.view = View::Settings),
    ("pengecualian", |s| s.settings_tab = settings::Tab::Exceptions),
    ("riwayat", |s| s.settings_tab = settings::Tab::History),
    ("tentang", |s| s.view = View::About),
    ("ketentuan", |s| s.about_tab = AboutTab::Terms),
    ("privasi", |s| s.about_tab = AboutTab::Privacy),
    ("lisensi", |s| s.about_tab = AboutTab::Licenses),
    ("menu", |s| s.preview = Some(None)),
    ("menu-perlindungan", |s| s.preview = Some(Some(Tab::Protection))),
    ("menu-disk", |s| s.preview = Some(Some(Tab::Disk))),
    ("menu-memori", |s| s.preview = Some(Some(Tab::Memory))),
    ("menu-baterai", |s| s.preview = Some(Some(Tab::Battery))),
    ("menu-cpu", |s| s.preview = Some(Some(Tab::Cpu))),
    ("menu-jaringan", |s| s.preview = Some(Some(Tab::Network))),
    ("menu-perangkat", |s| s.preview = Some(Some(Tab::Devices))),
    ("menu-pengaturan", |s| s.preview = Some(Some(Tab::Settings))),
    (REAL, |s| {
        // As a click on the icon would, but with the main window out of the way.
        s.preview = None;
        if let Some(tray::Action::Panel { icon, screen }) = s.tray.as_ref().and_then(|t| t.place()) {
            s.window_hidden = true;
            s.ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            let ctx = s.ctx.clone();
            s.toggle_menu(&ctx, icon, screen);
            s.menu.lock().unwrap().tab = Some(Tab::Cpu);
        }
    }),
];

pub struct Tour {
    dir: PathBuf,
    next: usize,
    since: Instant,
    began: bool,
    saved: Arc<AtomicBool>,
}

impl Tour {
    pub fn requested(env: &Env) -> Option<Tour> {
        let dir = PathBuf::from(std::env::var_os("SAPU_TOUR")?);
        if env.is_real() || std::fs::create_dir_all(&dir).is_err() {
            return None;
        }
        // `SAPU_TOUR_FROM=menu` skips to the step of that name.
        let from = std::env::var("SAPU_TOUR_FROM").unwrap_or_default();
        let next = STEPS.iter().position(|x| x.0 == from).unwrap_or(0);
        Some(Tour { dir, next, since: Instant::now(), began: false, saved: Arc::new(AtomicBool::new(true)) })
    }

    pub fn step(&mut self, s: &mut Sapu) {
        s.ctx.request_repaint();
        if s.job.is_some() || !self.saved.load(Relaxed) || Stage::get(&s.ctx).incomplete {
            self.since = Instant::now();
            return;
        }
        let Some((name, go)) = STEPS.get(self.next) else {
            s.quitting = true;
            s.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        if !self.began {
            go(s);
            (self.began, self.since) = (true, Instant::now());
        } else if self.since.elapsed() > if *name == REAL { SETTLE * 2 } else { SETTLE } {
            let (file, saved) = (self.dir.join(format!("{name}.png")), self.saved.clone());
            if *name == REAL {
                #[cfg(target_os = "macos")]
                for title in menu::TITLES {
                    eprintln!("{title}: {:?}", tray::frame(title));
                }
                let _ = std::process::Command::new("/usr/sbin/screencapture").arg("-x").arg(&file).status();
                (self.next, self.began) = (self.next + 1, false);
                return;
            }
            saved.store(false, Relaxed);
            s.ctx.request_screenshot(move |shot| {
                let [w, h] = shot.resolution();
                let rgb: Vec<u8> = shot.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
                if let Err(e) = image::save_buffer(&file, &rgb, w as u32, h as u32, image::ColorType::Rgb8) {
                    eprintln!("{}: {e}", file.display());
                }
                saved.store(true, Relaxed);
            });
            (self.next, self.began) = (self.next + 1, false);
        }
    }
}
