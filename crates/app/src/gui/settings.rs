//! Settings, the list of exceptions, and the history of removed files.

use super::*;
use sapu_core::history::{self, Batch, State};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tab { General, Exceptions, History }

/// Shorter ones are not worth interrupting anybody for.
const WORTH_TELLING: u64 = 50_000_000;
/// Logging in is busy enough without Sapu joining in.
const HEAD_START: Duration = Duration::from_secs(60);

pub(super) fn ago(when: u64) -> String {
    let s = sapu_core::settings::now().saturating_sub(when);
    match s {
        0..=59 => t("Baru saja", "Just now").into(),
        60..=3599 => tf!("{} menit lalu", "{} min ago", s / 60),
        3600..=86_399 => tf!("{} jam lalu", "{} h ago", s / 3600),
        86_400..=172_799 => t("Kemarin", "Yesterday").into(),
        _ => tf!("{} hari lalu", "{} days ago", s / 86_400),
    }
}

/// Lets the user point at something in macOS's own dialog. `None` if they changed their mind.
fn choose(env: &Env, app: bool) -> Result<Option<PathBuf>, String> {
    if !(cfg!(target_os = "macos") && env.is_real()) {
        return Err(t("hanya tersedia di macOS", "only available on macOS").into());
    }
    let ask = if app {
        "POSIX path of (choose file of type {\"com.apple.application-bundle\"} default location (POSIX file \"/Applications\"))"
    } else {
        "POSIX path of (choose folder)"
    };
    let out = std::process::Command::new("/usr/bin/osascript").args(["-e", "activate", "-e", ask]).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    match text.trim_end_matches('\n') {
        "" if out.status.success() || String::from_utf8_lossy(&out.stderr).contains("-128") => Ok(None),
        "" => Err(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
        path => Ok(Some(path.into())),
    }
}

fn line(ui: &mut Ui, title: &str, detail: &str, control: impl FnOnce(&mut Ui)) {
    card(ui, |ui| look::row_of(ui, 42.0, |ui| look::two_lines(ui, |ui| { ui.label(RichText::new(title).size(14.5).bold()); }, muted(detail)), control));
}

impl Sapu {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        match self.settings_tab {
            Tab::General => self.general(ui),
            Tab::Exceptions => self.exceptions(ui),
            Tab::History => self.history_page(ui),
        }
    }

    fn general(&mut self, ui: &mut Ui) {
        // Asking macOS is too slow for every frame; it was asked when this page was opened.
        let state = self.menu.lock().unwrap().login;
        let mut at_login = state == login::State::On;
        let was = at_login;
        let hint = if state == login::State::Blocked { t("Diblokir di System Settings", "Blocked in System Settings") } else { t("Hanya ikon di menu bar, tanpa jendela", "Only the menu bar icon, without a window") };
        line(ui, t("Buka saat login", "Open at login"), hint, |ui| menu::switch(ui, &mut at_login, t("Buka saat login", "Open at login")));
        if at_login != was {
            self.menu.lock().unwrap().acts.push(menu::Go::Login(at_login));
        }

        let mut s = self.settings.clone();
        let detail = if s.scan_every == 0 {
            t("Hanya mencari dan memberi tahu, tidak menghapus apa pun.", "Only looks and tells you. Nothing is removed.").to_owned()
        } else {
            tf!("Terakhir: {}. Tidak menghapus apa pun.", "Last: {}. Nothing is removed.", ago(s.last_scan).to_lowercase())
        };
        line(ui, t("Pemindaian terjadwal", "Scheduled scan"), &detail, |ui| {
            ui.allocate_ui_with_layout(vec2(310.0, 34.0), Layout::left_to_right(Align::Center), |ui| {
                tabs(ui, &mut s.scan_every, &[(0, t("Mati", "Off")), (1, t("Harian", "Daily")), (7, t("Mingguan", "Weekly")), (30, t("Bulanan", "Monthly"))]);
            });
        });
        if s.scan_every != self.settings.scan_every {
            // The first one comes after a full period, not the moment the switch is touched.
            s.last_scan = sapu_core::settings::now();
        }
        line(ui, t("Beri tahu bila ada versi baru", "Tell me about new versions"), t("Bertanya ke GitHub sekali sehari. Tidak ada data Anda yang dikirim.", "Asks GitHub once a day. None of your data is sent."),
            |ui| menu::switch(ui, &mut s.check_updates, t("Beri tahu bila ada versi baru", "Tell me about new versions")));
        line(ui, t("Catat pertumbuhan folder", "Keep track of folder growth"), t("Mengukur folder besar sekali sehari untuk Riwayat ruang. Hanya disimpan di Mac ini.", "Measures large folders once a day for the Space history. Only kept on this Mac."),
            |ui| menu::switch(ui, &mut s.measure, t("Catat pertumbuhan folder", "Keep track of folder growth")));
        self.store(s);

        let (mut check, idle) = (false, self.job.is_none());
        match self.newest.clone() {
            Some(v) => self.new_version(ui, &v),
            None => line(ui, &tf!("Sapu versi {}", "Sapu version {}", env!("CARGO_PKG_VERSION")), t("Lihat apakah ada yang lebih baru.", "See whether there is a newer one."),
                |ui| check = ui.add_enabled(idle, egui::Button::new(t("Periksa sekarang", "Check now"))).clicked()),
        }
        if check {
            self.cue(Cue::Press);
            self.start(|_, p, tx| {
                p.set_stage(t("Memeriksa versi terbaru", "Checking for a newer version"));
                let _ = tx.send(Msg::Latest(release::latest(), true));
            });
        }
    }

    pub(super) fn new_version(&mut self, ui: &mut Ui, v: &str) {
        let (mut install, idle) = (false, self.job.is_none());
        line(ui, &tf!("Sapu {v} sudah tersedia", "Sapu {v} is available"), &tf!("Anda memakai versi {}. Sapu akan terbuka lagi setelah dipasang.", "You have version {}. Sapu opens again once it is installed.", env!("CARGO_PKG_VERSION")), |ui| {
            install = primary(ui, idle, t("Perbarui", "Update"));
            // The way out if replacing the app does not work here.
            if ui.button(t("Lihat di GitHub", "See on GitHub")).clicked() {
                crate::about::open(release::LATEST);
            }
        });
        if install {
            self.cue(Cue::Press);
            let v = v.to_owned();
            self.start(move |env, p, tx| {
                let _ = tx.send(match release::upgrade(env, &v, p) {
                    Ok(app) => Msg::Replaced(app),
                    Err(e) => Msg::Notice(Err(tf!("Sapu tidak diperbarui: {e}", "Sapu was not updated: {e}"))),
                });
            });
        }
    }

    pub(super) fn store(&mut self, s: sapu_core::settings::Settings) {
        if s != self.settings {
            if let Err(e) = s.save(&self.env) {
                self.notice = Some(Err(tf!("Pilihan ini tidak bisa disimpan: {e}", "This choice could not be saved: {e}")));
            }
            self.settings = s;
        }
    }

    fn exceptions(&mut self, ui: &mut Ui) {
        let (idle, list) = (self.job.is_none(), self.env.rules.list.clone());
        let mut add = None;
        let title = if list.is_empty() { t("Belum ada pengecualian", "No exceptions yet").to_owned() } else { tf!("{} dikecualikan", "{} exceptions", list.len()) };
        summary(ui, View::Settings, Object::Shield, &title, t("Berkas, folder, dan aplikasi di sini tidak akan pernah dibuang Sapu.", "Sapu never removes the files, folders and apps listed here."), |ui| {
            ui.horizontal(|ui| {
                if primary(ui, idle, t("Tambah folder…", "Add folder…")) { add = Some(false); }
                if ui.add_enabled(idle, egui::Button::new(t("Tambah aplikasi…", "Add app…"))).clicked() { add = Some(true); }
            });
        });
        if list.is_empty() {
            ui.label(muted(t("Anda juga bisa menambahkannya dari hasil pindai, lewat ikon larangan di ujung baris.", "You can also add them from scan results, with the stop sign at the end of a row.")));
        }
        let mut drop = None;
        for p in &list {
            let app = fsutil::ext(p) == "app";
            let detail = if app { t("Aplikasi beserta cache, pengaturan, dan datanya", "App with its caches, settings and data").to_owned() } else { p.parent().map(|d| self.env.pretty(d)).unwrap_or_default() };
            let name = if app { p.file_stem() } else { p.file_name() }.unwrap_or_default().to_string_lossy().into_owned();
            line(ui, &name, &detail, |ui| {
                if ui.add_enabled(idle, egui::Button::new(t("Hapus dari daftar", "Remove from list"))).clicked() {
                    drop = Some(p.clone());
                }
            });
        }
        if let Some(p) = drop {
            self.except(&p, false);
        }
        if let Some(app) = add {
            self.start(move |env, p, tx| {
                p.set_stage(t("Menunggu pilihan Anda", "Waiting for your choice"));
                match choose(env, app) {
                    Ok(Some(path)) => { let _ = tx.send(Msg::Except(path)); }
                    Ok(None) => {}
                    Err(e) => { let _ = tx.send(Msg::Notice(Err(e))); }
                }
            });
        }
    }

    /// Puts something on the list of exceptions or takes it off.
    pub(super) fn except(&mut self, path: &std::path::Path, keep: bool) {
        let name = fsutil::name(path);
        match rules::change(&self.env, path, keep) {
            Err(e) => self.notice = Some(Err(format!("{name}: {e}"))),
            Ok(env) => {
                self.env = env;
                self.lens_refusals = None;
                if keep {
                    for (m, g) in &mut self.found {
                        // Suspicious items stay visible; only their removal is refused.
                        if *m != Module::Threats {
                            self.env.rules.filter(&self.env, g);
                        }
                    }
                    let env = &self.env;
                    env.rules.filter(env, &mut self.offload);
                    self.lens_picked.retain(|p, _| !env.rules.keeps(env, p));
                    self.notice = Some(Ok(tf!("{name} tidak akan disentuh lagi. Atur di Pengaturan › Pengecualian.", "{name} will not be touched again. Change this in Settings › Exceptions.")));
                } else {
                    self.notice = Some(Ok(tf!("{name} dihapus dari daftar pengecualian.", "{name} was taken off the list of exceptions.")));
                }
            }
        }
    }

    fn history_page(&mut self, ui: &mut Ui) {
        let batches = self.history.take().unwrap_or_else(|| history::load(&self.env));
        if batches.is_empty() {
            hero(ui, View::Settings, Object::Bin, t("Belum ada riwayat", "No history yet"), t("Semua yang dibuang Sapu tercatat di sini, dan bisa dikembalikan selama masih ada di Tempat Sampah.", "Everything Sapu removes is recorded here, and can be put back while it is still in the Trash."), None);
            self.history = Some(batches);
            return;
        }
        let here: Vec<_> = batches.iter().flat_map(|b| &b.entries).filter(|e| e.state == State::InTrash).collect();
        let (figure, detail) = match here.len() {
            0 => (t("Tidak ada yang bisa dikembalikan", "Nothing to put back").to_owned(), t("Semuanya sudah kembali atau sudah dihapus dari Tempat Sampah.", "Everything is back in its place or deleted from the Trash.").to_owned()),
            n => (human(here.iter().map(|e| e.size).sum()), tf!("{} masih bisa dikembalikan dari Tempat Sampah", "{} can still be put back from the Trash", pages::count(n))),
        };
        summary(ui, View::Settings, Object::Bin, &figure, &detail, |_| {});
        let (idle, mut back) = (self.job.is_none(), None);
        // Months of cleaning would make a very long page.
        for (n, b) in batches.iter().take(40).enumerate() {
            self.batch(ui, b, n == 0, idle, &mut back);
        }
        self.history = Some(batches);
        if let Some(entries) = back {
            self.cue(Cue::Press);
            self.start(move |env, p, tx| {
                p.set_stage(t("Mengembalikan", "Putting back"));
                let (mut n, mut failed) = (0, vec![]);
                for e in entries {
                    match history::restore(env, &e) {
                        Ok(()) => n += 1,
                        Err(why) => failed.push((e.path, why)),
                    }
                }
                let _ = tx.send(Msg::Restored(n, failed));
            });
        }
    }

    fn batch(&self, ui: &mut Ui, b: &Batch, first: bool, idle: bool, back: &mut Option<Vec<history::Entry>>) {
        let id = ui.make_persistent_id(("riwayat", b.when));
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(first);
        let turn = ui.ctx().animate_bool(id.with("panah"), open);
        card(ui, |ui| {
            let area = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 30.0));
            let click = ui.interact(area, id.with("kepala"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            click.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, ago(b.when)));
            row(ui, |ui| {
                look::chevron(ui, turn);
                ui.label(RichText::new(ago(b.when)).size(15.0).bold());
                ui.label(muted(pages::count(b.entries.len())));
            }, |ui| {
                let here: Vec<_> = b.entries.iter().filter(|e| e.state == State::InTrash).cloned().collect();
                if !here.is_empty() && ui.add_enabled(idle, egui::Button::new(t("Kembalikan semua", "Put all back"))).clicked() {
                    *back = Some(here);
                }
                let size: u64 = b.entries.iter().map(|e| e.size).sum();
                if size > 0 {
                    ui.label(RichText::new(human(size)).size(15.0).bold());
                }
            });
            if click.clicked() {
                open = !open;
                ui.data_mut(|d| d.insert_temp(id, open));
            }
            if !open {
                return;
            }
            ui.spacing_mut().item_spacing.y = 3.0;
            for e in b.entries.iter().take(ROWS) {
                row(ui, |ui| {
                    look::file_glyph(ui, e.path.extension().is_none());
                    ui.label(fsutil::name(&e.path)).on_hover_text(self.env.pretty(&e.path));
                    ui.label(muted(e.path.parent().map(|p| self.env.pretty(p)).unwrap_or_default()));
                }, |ui| match e.state {
                    State::InTrash => if ui.add_enabled(idle, egui::Button::new(t("Kembalikan", "Put back"))).clicked() { *back = Some(vec![e.clone()]); },
                    State::Restored => badge(ui, t("sudah kembali", "put back"), GOOD),
                    State::Gone => { ui.label(muted(t("sudah dihapus", "deleted"))); }
                });
            }
            if b.entries.len() > ROWS {
                ui.label(muted(tf!("… dan {} lagi", "… and {} more", b.entries.len() - ROWS)));
            }
        });
    }

    /// What Sapu does by itself: look for a new version, and scan when the user set a schedule.
    pub(super) fn keep_time(&mut self) {
        let now = sapu_core::settings::now();
        if self.tour.is_some() || self.started.elapsed() < HEAD_START {
            return;
        }
        self.note_space(now);
        let tx = self.tx.clone();
        // Measuring reads the whole disk, which can wait for the charger. Without permission it would only make
        // macOS ask about one folder after another.
        let on_battery = self.stat.as_ref().and_then(|s| s.battery.as_ref()).is_some_and(|b| !b.charging);
        if self.settings.measure_due(now) && !self.measuring && self.job.is_none() && !on_battery && self.access != Access::Missing {
            self.measuring = true;
            let (tx, env) = (tx.clone(), self.env.clone());
            std::thread::spawn(move || {
                sapu_core::trend::yield_to_others();
                let _ = tx.send(Msg::Measured(sapu_core::trend::measure(&env, true, &Progress::default()), false));
            });
        }
        if self.settings.check_due(now) && self.env.is_real() {
            self.store(sapu_core::settings::Settings { last_check: now, ..self.settings.clone() });
            std::thread::spawn(move || { let _ = tx.send(Msg::Latest(release::latest(), false)); });
        } else if self.settings.scan_due(now) && self.job.is_none() {
            self.store(sapu_core::settings::Settings { last_scan: now, ..self.settings.clone() });
            let env = self.env.clone();
            std::thread::spawn(move || {
                let p = Progress::default();
                let _ = tx.send(Msg::Quiet([Module::Junk, Module::Ai].map(|m| (m, m.scan(&env, &p))).into()));
            });
        }
    }

    pub(super) fn latest(&mut self, r: Result<String, String>, asked: bool) {
        match r {
            Ok(v) if apps::newer(&v, env!("CARGO_PKG_VERSION")) => {
                if !asked && self.settings.announced != v {
                    let text = tf!("Sapu {v} sudah tersedia. Buka Sapu untuk memasangnya.", "Sapu {v} is available. Open Sapu to install it.");
                    std::thread::spawn(move || monitor::notify(&text));
                    self.store(sapu_core::settings::Settings { announced: v.clone(), ..self.settings.clone() });
                }
                self.newest = Some(v);
            }
            Ok(_) if asked => self.notice = Some(Ok(t("Sapu sudah versi terbaru.", "Sapu is up to date.").into())),
            Err(e) if asked => self.notice = Some(Err(e)),
            _ => {}
        }
    }

    /// Results of a scheduled scan. They must not replace a list the user is looking through.
    pub(super) fn quiet(&mut self, results: Vec<(Module, Vec<Group>)>) {
        let bytes: u64 = results.iter().flat_map(|r| &r.1).map(Group::selected).sum();
        for (m, g) in results {
            if self.job.is_none() && (self.window_hidden || !self.found.contains_key(&m)) {
                self.found.insert(m, g);
            }
        }
        if bytes >= WORTH_TELLING {
            let text = tf!("{} bisa dibersihkan. Buka Sapu untuk meninjaunya.", "{} can be cleaned. Open Sapu to review it.", human(bytes));
            std::thread::spawn(move || monitor::notify(&text));
        }
    }
}
