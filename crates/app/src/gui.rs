use crate::cli::Module;
use crate::{tray, treemap};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use sapu_core::access::Access;
use sapu_core::apps::{App as Installed, Update};
use sapu_core::cloud::Account;
use sapu_core::lens::Node;
use sapu_core::monitor::Snapshot;
use sapu_core::performance::{Agent, TASKS};
use sapu_core::protection::Permission;
use sapu_core::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

const PINE: Color32 = Color32::from_rgb(18, 49, 43);
const PINE_LIGHT: Color32 = Color32::from_rgb(36, 78, 68);
const ON_PINE: Color32 = Color32::from_rgb(205, 222, 215);
const LEAF: Color32 = Color32::from_rgb(24, 122, 84);
const PAGE: Color32 = Color32::from_rgb(243, 246, 244);
const LINE: Color32 = Color32::from_rgb(218, 226, 221);
const INK: Color32 = Color32::from_rgb(24, 36, 32);
const MUTED: Color32 = Color32::from_rgb(92, 108, 101);
const AMBER: Color32 = Color32::from_rgb(160, 92, 8);
const RED: Color32 = Color32::from_rgb(178, 44, 38);
/// Rows drawn per group; more would make long lists sluggish.
const ROWS: usize = 200;

#[derive(Clone, Copy, PartialEq)]
enum View { Care, Cleanup, Protection, Performance, Apps, Clutter, Lens, Cloud, Status }

const NAV: &[(View, &str)] = &[
    (View::Care, "Perawatan Cerdas"),
    (View::Cleanup, "Pembersihan"),
    (View::Protection, "Perlindungan"),
    (View::Performance, "Performa"),
    (View::Apps, "Aplikasi"),
    (View::Clutter, "Berkas Saya"),
    (View::Lens, "Peta Disk"),
    (View::Cloud, "Cloud"),
    (View::Status, "Kondisi Mac"),
];

const CLEANUP: &[(Module, &str)] = &[(Module::Junk, "Sampah sistem"), (Module::Ai, "Sampah AI"), (Module::Mail, "Lampiran email"), (Module::System, "Cache sistem"), (Module::Trash, "Tempat sampah")];
const CLUTTER: &[(Module, &str)] = &[(Module::Large, "Besar & lama"), (Module::Duplicates, "Duplikat"), (Module::Similar, "Gambar mirip"), (Module::Downloads, "Unduhan")];
const CARE: &[(Module, &str, View)] = &[
    (Module::Junk, "Sampah sistem", View::Cleanup),
    (Module::Ai, "Sampah AI", View::Cleanup),
    (Module::Threats, "Item mencurigakan", View::Protection),
    (Module::Leftovers, "Sisa aplikasi", View::Apps),
    (Module::Duplicates, "Duplikat", View::Clutter),
];

#[derive(Clone, Copy, PartialEq)]
enum ProtectionTab { Threats, Privacy, Permissions }
#[derive(Clone, Copy, PartialEq)]
enum AppsTab { Uninstall, Updates, Leftovers }

/// What a pending removal applies to.
#[derive(Clone, PartialEq)]
enum Target { Modules(Vec<Module>), Plan, Lens }

enum Msg {
    Groups(Module, Vec<Group>),
    Apps(Vec<Installed>),
    Plan(Installed, Vec<Group>),
    Updates(Vec<Update>),
    Installed(Update, Result<String, String>),
    Lens(Option<Node>),
    Cloud(Vec<Account>),
    Agents(Vec<Agent>),
    Permissions(Result<Vec<Permission>, String>),
    Notice(Result<String, String>),
    Cleaned(Target, clean::Report),
    Done,
}

struct Sapu {
    env: Env,
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    stats: Receiver<Snapshot>,
    stat: Option<Snapshot>,
    cpu_history: Vec<f32>,
    view: View,
    cleanup: Module,
    clutter: Module,
    protection: ProtectionTab,
    apps_tab: AppsTab,
    job: Option<Arc<Progress>>,
    found: HashMap<Module, Vec<Group>>,
    apps: Option<Vec<Installed>>,
    filter: String,
    plan: Option<(Installed, Vec<Group>)>,
    updates: Option<Vec<Update>>,
    lens: Option<Node>,
    lens_path: Vec<usize>,
    /// Chosen in the disk map, with sizes. Survives moving between folders.
    lens_picked: BTreeMap<PathBuf, u64>,
    /// For the folder on screen: why each child cannot be removed, if so.
    lens_refusals: Option<(PathBuf, Vec<Option<String>>)>,
    access: Access,
    access_hidden: bool,
    tray: Option<tray::Tray>,
    alerts: monitor::Alerts,
    /// Window closed into the menu bar; the monitor thread slows down meanwhile.
    hidden: Arc<AtomicBool>,
    quitting: bool,
    cloud: Option<Vec<Account>>,
    agents: Option<Vec<Agent>>,
    permissions: Option<Result<Vec<Permission>, String>>,
    confirm: Option<Target>,
    notice: Option<Result<String, String>>,
    failures: Vec<(PathBuf, String)>,
}

pub fn run(env: Env) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Sapu").with_inner_size([1060.0, 700.0]).with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("Sapu", options, Box::new(|cc| Ok(Box::new(Sapu::new(env, cc.egui_ctx.clone())))))
}

fn theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [(Small, 12.0), (Body, 14.5), (Button, 14.5), (Heading, 25.0), (Monospace, 13.0)]
            .map(|(t, size)| (t, FontId::proportional(size))).into();
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(13.0, 6.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.icon_width = 18.0;
        s.spacing.window_margin = Margin::same(18);
        let v = &mut s.visuals;
        v.panel_fill = PAGE;
        v.window_fill = Color32::WHITE;
        v.extreme_bg_color = Color32::WHITE;
        v.override_text_color = Some(INK);
        v.selection.bg_fill = LEAF;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = LEAF;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(7);
        }
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(228, 235, 231);
        v.widgets.inactive.bg_fill = Color32::from_rgb(214, 224, 218);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(176, 192, 184));
        v.disabled_alpha = 0.75;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(214, 225, 219);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, LEAF);
    });
}

fn muted(s: impl Into<String>) -> RichText {
    RichText::new(s).color(MUTED).size(13.0)
}

fn primary(ui: &mut Ui, enabled: bool, text: &str) -> bool {
    let fill = if enabled { LEAF } else { Color32::from_rgb(112, 136, 125) };
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(fill)).clicked()
}

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, LINE)).corner_radius(9).inner_margin(Margin::symmetric(14, 11)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// A row with flexible content on the left and fixed content on the right.
fn row(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
            ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(false), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                left(ui);
            });
        });
    });
}

fn header(ui: &mut Ui, title: &str, detail: &str) {
    ui.heading(RichText::new(title).strong());
    ui.label(muted(detail));
    ui.add_space(8.0);
}

fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, all: &[(T, &str)]) {
    ui.horizontal(|ui| {
        for (t, name) in all {
            let on = *current == *t;
            let text = RichText::new(*name).color(if on { Color32::WHITE } else { INK });
            if ui.add(egui::Button::new(text).fill(if on { PINE_LIGHT } else { Color32::from_rgb(228, 235, 231) })).clicked() {
                *current = *t;
            }
        }
    });
    ui.add_space(6.0);
}

fn meter(ui: &mut Ui, title: &str, value: String, detail: String, fraction: f32) {
    card(ui, |ui| {
        row(ui, |ui| { ui.label(title); }, |ui| { ui.label(RichText::new(value).strong()); });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
        ui.painter().rect_filled(r, 3.5, LINE);
        let mut f = r;
        f.set_width(r.width() * fraction.clamp(0.0, 1.0));
        ui.painter().rect_filled(f, 3.5, if fraction > 0.9 { RED } else { LEAF });
        ui.label(muted(detail));
    });
}

/// Checkbox lists shared by every module that finds files.
fn group_list(ui: &mut Ui, env: &Env, groups: &mut [Group]) {
    for (gi, g) in groups.iter_mut().enumerate() {
        card(ui, |ui| {
            let id = ui.make_persistent_id(("group", gi, &g.title));
            let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(gi == 0 || g.keep_one);
            let (n, on) = (g.items.len(), g.items.iter().filter(|i| i.selected).count());
            let read_only = g.removal == Removal::ReadOnly;
            let total = g.total();
            row(ui, |ui| {
                if !g.keep_one && !read_only {
                    let mut all = on == n;
                    let c = ui.add(egui::Checkbox::without_text(&mut all).indeterminate(on > 0 && on < n));
                    if c.clicked() {
                        g.items.iter_mut().for_each(|i| i.selected = all);
                    }
                }
                ui.label(RichText::new(&g.title).strong());
                if g.safety == Safety::Review {
                    ui.label(RichText::new("perlu ditinjau").color(AMBER).size(12.0));
                }
            }, |ui| {
                if ui.button(if open { "Tutup" } else { "Lihat" }).clicked() {
                    open = !open;
                    ui.data_mut(|d| d.insert_temp(id, open));
                }
                ui.label(RichText::new(human(total)).strong());
                ui.label(muted(format!("{n} item")));
            });
            if !g.detail.is_empty() {
                ui.label(muted(&g.detail));
            }
            if !open {
                return;
            }
            ui.separator();
            for i in 0..n.min(ROWS) {
                // The last unselected copy cannot be ticked.
                let last = g.keep_one && !g.items[i].selected && on + 1 >= n;
                let item = &mut g.items[i];
                let (size, path) = (item.size, item.path.clone());
                row(ui, |ui| {
                    if !read_only {
                        ui.add_enabled(!last, egui::Checkbox::without_text(&mut item.selected))
                            .on_disabled_hover_text("Minimal satu salinan harus tersisa");
                    }
                    ui.label(&item.label).on_hover_text(env.pretty(&item.path));
                    ui.label(muted(&item.note)).on_hover_text(&item.note);
                }, |ui| {
                    ui.label(human(size));
                    if ui.small_button("Finder").on_hover_text("Tampilkan di Finder").clicked() {
                        reveal(&path);
                    }
                });
            }
            if n > ROWS {
                ui.label(RichText::new(format!("… dan {} item lain yang lebih kecil, mengikuti pilihan grup", n - ROWS)).color(AMBER));
            }
        });
    }
}

fn reveal(path: &std::path::Path) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status();
    }
}

impl Sapu {
    fn new(env: Env, ctx: egui::Context) -> Sapu {
        theme(&ctx);
        let (tx, rx) = channel();
        let (stat_tx, stats) = channel();
        let c = ctx.clone();
        let hidden = Arc::new(AtomicBool::new(false));
        let slow = hidden.clone();
        std::thread::spawn(move || {
            let Ok(mut m) = monitor::Monitor::new() else { return };
            loop {
                std::thread::sleep(Duration::from_secs(if slow.load(Relaxed) { 10 } else { 2 }));
                if stat_tx.send(m.sample()).is_err() {
                    return;
                }
                c.request_repaint();
            }
        });
        let (access, tray) = (access::full_disk(&env), tray::Tray::new(&ctx));
        Sapu {
            lens_picked: BTreeMap::new(), lens_refusals: None, access, access_hidden: false, tray, alerts: Default::default(), hidden, quitting: false,
            env, ctx, tx, rx, stats, stat: None, cpu_history: vec![], view: View::Care,
            cleanup: Module::Junk, clutter: Module::Large, protection: ProtectionTab::Threats, apps_tab: AppsTab::Uninstall,
            job: None, found: HashMap::new(), apps: None, filter: String::new(), plan: None, updates: None,
            lens: None, lens_path: vec![], cloud: None, agents: None, permissions: None, confirm: None, notice: None, failures: vec![],
        }
    }

    /// Runs work off the UI thread. One job at a time keeps results and progress unambiguous.
    fn start(&mut self, work: impl FnOnce(&Env, &Progress, &Sender<Msg>) + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        let p = Arc::new(Progress::default());
        self.job = Some(p.clone());
        self.notice = None;
        self.failures.clear();
        let (env, tx, ctx) = (self.env.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // A panicking scanner must not leave the window stuck in its busy state.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&env, &p, &tx)));
            if r.is_err() {
                let _ = tx.send(Msg::Notice(Err("Terjadi kesalahan internal; pekerjaan dihentikan.".into())));
            }
            let _ = tx.send(Msg::Done);
            ctx.request_repaint();
        });
    }

    fn scan(&mut self, modules: Vec<Module>) {
        self.start(move |env, p, tx| {
            for m in modules {
                let g = m.scan(env, p);
                // A cancelled scan is incomplete, so its results are not shown.
                if p.cancelled() {
                    return;
                }
                let _ = tx.send(Msg::Groups(m, g));
            }
        });
    }

    fn load_apps(&mut self) {
        self.start(|env, p, tx| {
            let v = apps::list(env, p);
            if !p.cancelled() {
                let _ = tx.send(Msg::Apps(v));
            }
        });
    }

    fn load_agents(&mut self) {
        self.start(|env, _, tx| { let _ = tx.send(Msg::Agents(performance::agents(env))); });
    }

    fn receive(&mut self) {
        while let Ok(s) = self.stats.try_recv() {
            self.cpu_history.push(s.cpu);
            if self.cpu_history.len() > 90 {
                self.cpu_history.remove(0);
            }
            if let Some(t) = &self.tray {
                t.update(&s);
                for text in self.alerts.update(&monitor::health(&s), std::time::Instant::now()) {
                    std::thread::spawn(move || monitor::notify(&text));
                }
            }
            if self.access == Access::Missing {
                self.access = access::full_disk(&self.env);
            }
            self.stat = Some(s);
        }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Groups(m, g) => { self.found.insert(m, g); }
                Msg::Apps(a) => self.apps = Some(a),
                Msg::Plan(a, g) => self.plan = Some((a, g)),
                Msg::Updates(u) => self.updates = Some(u),
                Msg::Installed(u, r) => {
                    if r.is_ok() {
                        self.updates.iter_mut().for_each(|v| v.retain(|x| x.app.path != u.app.path));
                        self.apps = None;
                        self.found.remove(&Module::Trash);
                    }
                    self.notice = Some(r.map_err(|e| format!("{}: {e}", u.app.name)));
                }
                Msg::Lens(n) => {
                    if n.is_none() {
                        self.notice = Some(Err("Folder tidak dapat dibaca.".into()));
                    }
                    self.lens = n;
                    self.lens_path.clear();
                    self.lens_picked.clear();
                    self.lens_refusals = None;
                }
                Msg::Cloud(c) => self.cloud = Some(c),
                Msg::Agents(a) => self.agents = Some(a),
                Msg::Permissions(p) => self.permissions = Some(p),
                Msg::Notice(n) => self.notice = Some(n),
                Msg::Cleaned(target, r) => {
                    let how = if r.trashed { "dipindahkan ke Tempat Sampah. Kosongkan untuk membebaskan ruang." } else { "dihapus permanen." };
                    self.notice = Some(if r.removed == 0 {
                        Err("Tidak ada item yang dihapus.".into())
                    } else {
                        Ok(format!("{} item ({}) {how}", r.removed, human(r.bytes)))
                    });
                    self.failures = r.failed;
                    // Drop what is gone; everything else stays reviewable.
                    let prune = |gs: &mut Vec<Group>| {
                        for g in gs.iter_mut() {
                            g.items.retain(|i| i.path.symlink_metadata().is_ok());
                        }
                        gs.retain(|g| g.items.len() > g.keep_one as usize);
                    };
                    self.found.values_mut().for_each(prune);
                    if target == Target::Plan {
                        self.plan = None;
                        if let Some(a) = &mut self.apps {
                            a.retain(|a| a.path.exists());
                        }
                    }
                    self.found.remove(&Module::Trash);
                    self.prune_lens();
                }
                Msg::Done => self.job = None,
            }
        }
    }

    /// Brings the disk map in line with what a clean just removed.
    fn prune_lens(&mut self) {
        let gone: Vec<PathBuf> = self.lens_picked.keys().filter(|p| p.symlink_metadata().is_err()).cloned().collect();
        let Some(root) = &mut self.lens else { return };
        let mut here = &*root;
        for i in &self.lens_path {
            here = &here.children[*i];
        }
        let here = here.path.clone();
        for p in &gone {
            lens::detach(root, p);
            self.lens_picked.remove(p);
        }
        // Sizes changed the order, so find the open folder again.
        self.lens_path = lens::locate(root, &here);
        self.lens_refusals = None;
    }

    fn targeted(&self, t: &Target) -> Vec<Group> {
        match t {
            Target::Modules(ms) => ms.iter().filter_map(|m| self.found.get(m)).flatten().cloned().collect(),
            Target::Lens => {
                let mut g = Group::new("Dipilih dari Peta Disk", "", Safety::Safe);
                g.manual = true;
                for (p, size) in &self.lens_picked {
                    // A folder already covers everything chosen inside it.
                    if !p.ancestors().skip(1).any(|a| self.lens_picked.contains_key(a)) {
                        g.push(p.clone(), *size, "");
                    }
                }
                vec![g]
            }
            Target::Plan => self.plan.iter().flat_map(|p| p.1.clone()).collect(),
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.label(RichText::new("Sapu").size(24.0).strong().color(Color32::WHITE));
        ui.add_space(12.0);
        for (v, name) in NAV {
            let on = self.view == *v;
            let b = egui::Button::new(RichText::new(*name).color(if on { Color32::WHITE } else { ON_PINE }))
                .fill(if on { PINE_LIGHT } else { Color32::TRANSPARENT }).stroke(Stroke::NONE)
                .right_text("").min_size(vec2(ui.available_width(), 32.0));
            if ui.add(b).clicked() {
                self.view = *v;
            }
        }
        if let Some(s) = &self.stat {
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.label(RichText::new(format!("{} tersisa", human(s.disk_free))).size(13.0).color(ON_PINE));
                ui.label(RichText::new(format!("CPU {:.0}%   RAM {:.0}%", s.cpu, s.mem_used as f32 / s.mem_total.max(1) as f32 * 100.0)).size(13.0).color(ON_PINE));
            });
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        if let Some(p) = self.job.clone() {
            card(ui, |ui| row(ui, |ui| {
                ui.spinner();
                ui.label(p.stage());
                ui.label(muted(format!("{} berkas", p.files())));
            }, |ui| {
                if p.cancelled() { ui.label(muted("Menghentikan…")); } else if ui.button("Batalkan").clicked() { p.cancel(); }
            }));
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        let mut dismiss = false;
        if let Some(n) = &self.notice {
            let (text, color) = match n { Ok(t) => (t, LEAF), Err(t) => (t, RED) };
            card(ui, |ui| {
                ui.horizontal_top(|ui| {
                    dismiss = ui.button("Tutup").clicked();
                    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                });
                if !self.failures.is_empty() {
                    ui.collapsing(format!("{} item dilewati", self.failures.len()), |ui| {
                        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                            for (p, why) in &self.failures {
                                ui.label(muted(format!("{} — {why}", self.env.pretty(p))));
                            }
                        });
                    });
                }
            });
        }
        if dismiss {
            self.notice = None;
            self.failures.clear();
        }
    }

    /// Explains Full Disk Access while it is missing. macOS has no prompt an app could trigger.
    fn access_card(&mut self, ui: &mut Ui) {
        if self.access != Access::Missing || self.access_hidden {
            return;
        }
        card(ui, |ui| {
            ui.label(RichText::new("Sapu belum bisa membaca semua folder").strong().color(AMBER));
            ui.label("Tanpa izin Full Disk Access, Tempat Sampah, Mail, Safari, dan izin aplikasi tampak kosong.");
            for step in ["1. Klik Buka pengaturan, lalu masukkan kata sandi Mac bila diminta.", "2. Nyalakan Sapu di daftar. Bila belum ada, klik + dan pilih Sapu.app.", "3. Keluar dari Sapu, lalu buka lagi."] {
                ui.label(muted(step));
            }
            ui.horizontal(|ui| {
                if primary(ui, true, "Buka pengaturan") && let Err(e) = access::open_settings(&self.env) {
                    self.notice = Some(Err(e));
                }
                if ui.button("Nanti saja").clicked() {
                    self.access_hidden = true;
                }
            });
        });
        ui.add_space(6.0);
    }

    fn care(&mut self, ui: &mut Ui) {
        header(ui, "Perawatan Cerdas", "Lima pemeriksaan sekaligus. Hanya cache dan log yang dipilih otomatis; sisanya Anda yang memutuskan.");
        self.access_card(ui);
        let idle = self.job.is_none();
        let safe: Vec<Module> = vec![Module::Junk, Module::Ai];
        let bytes: u64 = self.targeted(&Target::Modules(safe.clone())).iter().map(Group::selected).sum();
        let scanned = CARE.iter().any(|c| self.found.contains_key(&c.0));
        ui.horizontal(|ui| {
            if scanned && primary(ui, idle && bytes > 0, &format!("Bersihkan {}", human(bytes))) {
                self.confirm = Some(Target::Modules(safe));
            }
            let again = if scanned { ui.add_enabled(idle, egui::Button::new("Pindai ulang")).clicked() } else { primary(ui, idle, "Mulai pemindaian") };
            if again {
                self.found.clear();
                self.scan(CARE.iter().map(|c| c.0).collect());
            }
        });
        ui.add_space(6.0);
        for (m, title, view) in CARE {
            let found = self.found.get(m).map(|g| (g.iter().map(Group::reclaimable).sum::<u64>(), g.iter().map(|g| g.items.len()).sum::<usize>()));
            let mut open = false;
            card(ui, |ui| row(ui, |ui| { ui.label(RichText::new(*title).strong()); }, |ui| match found {
                None => { ui.label(muted("Belum dipindai")); }
                Some((_, 0)) => { ui.label(RichText::new("Bersih").color(LEAF)); }
                Some((size, n)) => {
                    open = ui.button("Tinjau").clicked();
                    ui.label(RichText::new(if *m == Module::Threats { format!("{n} temuan") } else { human(size) }).strong());
                }
            }));
            if open {
                self.view = *view;
                match m {
                    Module::Junk | Module::Ai => self.cleanup = *m,
                    Module::Threats => self.protection = ProtectionTab::Threats,
                    Module::Leftovers => self.apps_tab = AppsTab::Leftovers,
                    _ => self.clutter = *m,
                }
            }
        }
        if let Some(s) = &self.stat {
            for (_, w) in monitor::health(s) {
                ui.label(RichText::new(w).color(AMBER));
            }
        }
    }

    /// Scan button, results and removal button for one module.
    fn module(&mut self, ui: &mut Ui, m: Module) {
        let idle = self.job.is_none();
        let groups = self.found.get(&m);
        let (n, bytes) = groups.map(|g| {
            let sel = g.iter().flat_map(|g| &g.items).filter(|i| i.selected);
            sel.fold((0, 0), |a, i| (a.0 + 1, a.1 + i.size))
        }).unwrap_or_default();
        let (scanned, empty) = (groups.is_some(), groups.is_some_and(Vec::is_empty));
        ui.horizontal(|ui| {
            if !scanned {
                if primary(ui, idle, "Pindai") {
                    self.scan(vec![m]);
                }
                return;
            }
            let verb = if [Module::Trash, Module::System].contains(&m) { "Hapus permanen" } else { "Buang" };
            if !empty && primary(ui, idle && n > 0, &format!("{verb} {n} item ({})", human(bytes))) {
                self.confirm = Some(Target::Modules(vec![m]));
            }
            if ui.add_enabled(idle, egui::Button::new("Pindai ulang")).clicked() {
                self.scan(vec![m]);
            }
        });
        ui.add_space(4.0);
        if self.access == Access::Missing && [Module::Mail, Module::Trash, Module::Privacy].contains(&m) {
            self.access_hidden = false;
            self.access_card(ui);
        } else if empty {
            ui.label(RichText::new("Tidak ada yang ditemukan.").color(LEAF));
        }
        if let Some(g) = self.found.get_mut(&m) {
            ui.push_id(m, |ui| group_list(ui, &self.env, g));
        }
    }

    fn protection(&mut self, ui: &mut Ui) {
        header(ui, "Perlindungan", "Pemeriksaan pola mencurigakan dan jejak privasi. Ini bukan pengganti antivirus.");
        tabs(ui, &mut self.protection, &[(ProtectionTab::Threats, "Item mencurigakan"), (ProtectionTab::Privacy, "Jejak privasi"), (ProtectionTab::Permissions, "Izin aplikasi")]);
        match self.protection {
            ProtectionTab::Threats => self.module(ui, Module::Threats),
            ProtectionTab::Privacy => self.module(ui, Module::Privacy),
            ProtectionTab::Permissions => {
                let idle = self.job.is_none();
                if primary(ui, idle, "Muat daftar izin") {
                    self.start(|env, _, tx| { let _ = tx.send(Msg::Permissions(protection::permissions(env))); });
                }
                let mut reset = None;
                match &self.permissions {
                    Some(Err(e)) => { ui.colored_label(RED, e); }
                    Some(Ok(v)) if v.is_empty() => { ui.label("Belum ada izin yang tercatat."); }
                    Some(Ok(v)) => for x in v {
                        card(ui, |ui| row(ui, |ui| {
                            ui.label(RichText::new(protection::service_title(&x.service)).strong());
                            ui.label(muted(&x.client));
                        }, |ui| {
                            if ui.add_enabled(idle, egui::Button::new("Cabut")).on_hover_text("Aplikasi harus meminta izin lagi").clicked() {
                                reset = Some(x.clone());
                            }
                            ui.label(if x.allowed { "Diizinkan" } else { "Ditolak" });
                        }));
                    },
                    None => {}
                }
                if let Some(x) = reset {
                    self.start(move |env, _, tx| {
                        let r = protection::reset_permission(env, &x).map(|_| format!("Izin untuk {} dicabut.", x.client));
                        let _ = tx.send(Msg::Notice(r));
                        let _ = tx.send(Msg::Permissions(protection::permissions(env)));
                    });
                }
            }
        }
    }

    fn performance(&mut self, ui: &mut Ui) {
        header(ui, "Performa", "Atur yang berjalan otomatis dan jalankan tugas perawatan bila ada gejala.");
        let idle = self.job.is_none();
        ui.label(RichText::new("Berjalan otomatis").strong().size(17.0));
        ui.horizontal(|ui| {
            if ui.add_enabled(idle, egui::Button::new("Muat daftar")).clicked() {
                self.load_agents();
            }
            if ui.button("Buka pengaturan Login Items").clicked() && let Err(e) = performance::open_login_settings(&self.env) {
                self.notice = Some(Err(e));
            }
        });
        let mut toggle = None;
        for a in self.agents.iter().flatten() {
            card(ui, |ui| {
                row(ui, |ui| {
                    ui.label(RichText::new(&a.label).strong());
                    if a.program_missing {
                        ui.label(RichText::new("program hilang").color(AMBER).size(12.0));
                    }
                }, |ui| {
                    if a.user_owned {
                        let text = if a.enabled { "Nonaktifkan" } else { "Aktifkan" };
                        if ui.add_enabled(idle, egui::Button::new(text)).clicked() {
                            toggle = Some(a.clone());
                        }
                    } else {
                        ui.label(muted(if a.daemon { "daemon sistem" } else { "semua pengguna" }));
                    }
                });
                ui.add(egui::Label::new(muted(a.args.join(" "))).truncate());
            });
        }
        if let Some(a) = toggle {
            self.start(move |env, _, tx| {
                let r = performance::set_enabled(env, &a, !a.enabled);
                let _ = tx.send(Msg::Notice(r.map(|_| format!("{} {}.", a.label, if a.enabled { "dinonaktifkan" } else { "diaktifkan" }))));
                let _ = tx.send(Msg::Agents(performance::agents(env)));
            });
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Tugas perawatan").strong().size(17.0));
        for t in TASKS {
            card(ui, |ui| {
                let mut go = false;
                row(ui, |ui| { ui.label(RichText::new(t.title).strong()); }, |ui| {
                    go = ui.add_enabled(idle, egui::Button::new("Jalankan")).clicked();
                    if t.admin { ui.label(muted("perlu admin")); }
                });
                ui.label(muted(t.detail));
                if go {
                    self.start(move |env, p, tx| {
                        p.set_stage(t.title);
                        let r = performance::run_task(env, t).map(|o| if o.is_empty() { format!("{}: selesai.", t.title) } else { format!("{}: {o}", t.title) });
                        let _ = tx.send(Msg::Notice(r));
                    });
                }
            });
        }
    }

    fn apps(&mut self, ui: &mut Ui) {
        header(ui, "Aplikasi", "Hapus aplikasi sampai ke sisa berkasnya dan periksa versi terbaru.");
        tabs(ui, &mut self.apps_tab, &[(AppsTab::Uninstall, "Hapus aplikasi"), (AppsTab::Updates, "Pembaruan"), (AppsTab::Leftovers, "Sisa aplikasi")]);
        let idle = self.job.is_none();
        match self.apps_tab {
            AppsTab::Leftovers => self.module(ui, Module::Leftovers),
            AppsTab::Updates => {
                ui.label(muted("Menghubungi server masing-masing pembuat aplikasi. Hanya mencakup aplikasi dengan pembaruan Sparkle. Tanda tangan diperiksa sebelum dipasang, dan versi lama masuk Tempat Sampah."));
                if primary(ui, idle, "Periksa pembaruan") {
                    self.start(|env, p, tx| { let _ = tx.send(Msg::Updates(apps::updates(&apps::list(env, p), p))); });
                }
                let mut install = None;
                match &self.updates {
                    Some(u) if u.is_empty() => { ui.colored_label(LEAF, "Tidak ada pembaruan yang ditemukan."); }
                    Some(u) => for x in u {
                        card(ui, |ui| row(ui, |ui| {
                            ui.label(RichText::new(&x.app.name).strong());
                            ui.label(format!("{} → {}", x.app.version, x.latest));
                        }, |ui| {
                            match &x.blocked {
                                None => if primary(ui, idle, "Pasang") { install = Some(x.clone()); },
                                Some(why) => { ui.label(muted("tidak bisa dipasang dari sini")).on_hover_text(why); }
                            }
                            if ui.button("Buka aplikasi").on_hover_text("Perbarui dari dalam aplikasinya").clicked() && cfg!(target_os = "macos") {
                                let _ = std::process::Command::new("/usr/bin/open").arg(&x.app.path).status();
                            }
                        }));
                    },
                    None => {}
                }
                if let Some(u) = install {
                    self.start(move |env, p, tx| {
                        let r = install::install(env, &u, p);
                        let _ = tx.send(Msg::Installed(u, r));
                    });
                }
            }
            AppsTab::Uninstall => {
                if let Some((app, groups)) = &mut self.plan {
                    let (mut back, mut go) = (false, false);
                    let bytes: u64 = groups.iter().map(Group::selected).sum();
                    ui.horizontal(|ui| {
                        back = ui.button("Kembali").clicked();
                        go = primary(ui, idle && bytes > 0, &format!("Hapus {} ({})", app.name, human(bytes)));
                    });
                    group_list(ui, &self.env, groups);
                    if go {
                        if self.env.is_real() && monitor::is_running(&app.name) {
                            self.notice = Some(Err(format!("Tutup {} terlebih dahulu.", app.name)));
                        } else {
                            self.confirm = Some(Target::Plan);
                        }
                    }
                    if back {
                        self.plan = None;
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    if primary(ui, idle, if self.apps.is_some() { "Muat ulang" } else { "Tampilkan aplikasi" }) {
                        self.load_apps();
                    }
                    if self.apps.is_some() {
                        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Cari aplikasi").desired_width(200.0));
                    }
                });
                let (q, mut pick) = (self.filter.to_lowercase(), None);
                for a in self.apps.iter().flatten().filter(|a| a.name.to_lowercase().contains(&q)) {
                    card(ui, |ui| row(ui, |ui| {
                        ui.label(RichText::new(&a.name).strong());
                        ui.label(muted(format!("{}  {}", a.version, a.id)));
                    }, |ui| {
                        if ui.add_enabled(idle, egui::Button::new("Hapus…")).clicked() {
                            pick = Some(a.clone());
                        }
                        ui.label(human(a.size));
                    }));
                }
                if let Some(a) = pick {
                    self.start(move |env, p, tx| {
                        let g = apps::uninstall_plan(env, &a, p);
                        if !p.cancelled() {
                            let _ = tx.send(Msg::Plan(a, g));
                        }
                    });
                }
            }
        }
    }

    fn lens(&mut self, ui: &mut Ui) {
        header(ui, "Peta Disk", "Luas kotak sebanding dengan ukuran. Klik folder untuk masuk, centang di daftar untuk membuang.");
        let idle = self.job.is_none();
        ui.horizontal(|ui| {
            let mut go = None;
            if primary(ui, idle, "Pindai folder home") { go = Some(self.env.home.clone()); }
            if ui.add_enabled(idle, egui::Button::new("Pindai seluruh disk")).clicked() { go = Some(self.env.root.clone()); }
            if let Some(root) = go {
                self.start(move |_, p, tx| {
                    let n = lens::scan(&root, p);
                    if !p.cancelled() {
                        let _ = tx.send(Msg::Lens(n));
                    }
                });
            }
        });
        let (count, bytes) = if self.lens_picked.is_empty() { (0, 0) } else {
            let g = &self.targeted(&Target::Lens)[0];
            (g.items.len(), g.total())
        };
        if count > 0 {
            ui.horizontal(|ui| {
                if primary(ui, idle, &format!("Buang {count} item ({})", human(bytes))) {
                    self.confirm = Some(Target::Lens);
                }
                if ui.button("Batalkan pilihan").clicked() {
                    self.lens_picked.clear();
                }
            });
        }
        let Some(root) = &self.lens else { return };
        let (mut node, mut jump, mut enter_child) = (root, None, None);
        ui.horizontal_wrapped(|ui| {
            for depth in 0..=self.lens_path.len() {
                if depth > 0 {
                    node = &node.children[self.lens_path[depth - 1]];
                    ui.label(muted("›"));
                }
                let name = if depth == 0 { self.env.pretty(&node.path) } else { node.name.clone() };
                if ui.link(name).clicked() {
                    jump = Some(depth);
                }
            }
            ui.label(RichText::new(human(node.size)).strong());
        });
        if node.denied {
            ui.colored_label(AMBER, "Folder ini tidak dapat dibaca. Beri Sapu izin Full Disk Access.");
        }

        if self.lens_refusals.as_ref().is_none_or(|r| r.0 != node.path) {
            let why = node.children.iter().map(|c| safety::check_manual(&self.env, &c.path).err().map(|e| e.to_string())).collect();
            self.lens_refusals = Some((node.path.clone(), why));
        }
        let refusals = &self.lens_refusals.as_ref().unwrap().1;

        let full = ui.available_rect_before_wrap();
        let full = egui::Rect::from_min_size(full.min, vec2(full.width(), full.height().max(260.0)));
        ui.allocate_rect(full, Sense::hover());
        let (area, list) = full.split_left_right_at_x(full.right() - 290.0);
        let mut side = ui.new_child(egui::UiBuilder::new().max_rect(list.with_min_x(list.left() + 12.0)));
        egui::ScrollArea::vertical().id_salt(&node.path).auto_shrink(false).show(&mut side, |ui| {
            for (i, c) in node.children.iter().enumerate() {
                row(ui, |ui| {
                    // Inside a chosen folder everything is already included.
                    let covered = c.path.ancestors().skip(1).any(|a| self.lens_picked.contains_key(a));
                    let mut on = covered || self.lens_picked.contains_key(&c.path);
                    let ok = refusals[i].is_none() && !covered && idle;
                    let why = refusals[i].as_deref().unwrap_or(if covered { "sudah termasuk dalam folder yang dipilih" } else { "tunggu pekerjaan selesai" });
                    if ui.add_enabled(ok, egui::Checkbox::without_text(&mut on)).on_disabled_hover_text(why).changed() {
                        if on {
                            self.lens_picked.insert(c.path.clone(), c.size);
                        } else {
                            self.lens_picked.remove(&c.path);
                        }
                    }
                    if c.children.is_empty() {
                        ui.label(&c.name);
                    } else if ui.link(&c.name).clicked() {
                        enter_child = Some(i);
                    }
                }, |ui| {
                    if ui.small_button("Finder").on_hover_text("Tampilkan di Finder").clicked() {
                        reveal(&c.path);
                    }
                    ui.label(human(c.size));
                });
            }
            if node.other.0 > 0 {
                ui.label(muted(format!("{} item lain, {}", node.other.0, human(node.other.1))));
            }
        });
        let mut sizes: Vec<f32> = node.children.iter().map(|c| c.size as f32).filter(|s| *s > 0.0).collect();
        let shown = sizes.len();
        if node.other.1 > 0 {
            sizes.push(node.other.1 as f32);
        }
        for (i, r) in treemap::layout(&sizes, area).into_iter().enumerate() {
            let r = r.shrink(1.5);
            if r.width() < 2.0 || r.height() < 2.0 {
                continue;
            }
            let child = (i < shown).then(|| &node.children[i]);
            let (name, size) = child.map(|c| (c.name.clone(), c.size)).unwrap_or((format!("{} item lain", node.other.0), node.other.1));
            let enter = child.is_some_and(|c| !c.children.is_empty());
            let resp = ui.interact(r, ui.scope_id().with(("map", i)), if enter { Sense::click() } else { Sense::hover() });
            // Folders are green, files are grey; larger entries are darker.
            let t = 1.0 - (i as f32 / 12.0).min(1.0);
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
            let fill = if enter { Color32::from_rgb(mix(120, 24), mix(172, 104), mix(148, 76)) } else { Color32::from_rgb(mix(150, 84), mix(164, 100), mix(158, 94)) };
            ui.painter().rect_filled(r, 5.0, if resp.hovered() { fill.gamma_multiply(0.85) } else { fill });
            if r.width() > 64.0 && r.height() > 38.0 {
                let p = ui.painter().with_clip_rect(r.shrink(6.0));
                let ink = if t > 0.35 { Color32::WHITE } else { INK };
                p.text(r.min + vec2(8.0, 6.0), Align2::LEFT_TOP, &name, FontId::proportional(14.0), ink);
                p.text(r.min + vec2(8.0, 23.0), Align2::LEFT_TOP, human(size), FontId::proportional(12.0), ink);
            }
            let resp = resp.on_hover_text(format!("{name}\n{}", human(size)));
            if resp.clicked() {
                enter_child = Some(i);
            }
        }
        if let Some(d) = jump {
            self.lens_path.truncate(d);
        } else if let Some(i) = enter_child {
            self.lens_path.push(i);
        }
    }

    fn cloud(&mut self, ui: &mut Ui) {
        header(ui, "Cloud", "Ruang disk yang dipakai folder cloud di Mac ini. Hanya baca: menghapus di sini akan menghapus di cloud.");
        if primary(ui, self.job.is_none(), "Pindai folder cloud") {
            self.start(|env, p, tx| {
                let v = cloud::scan(env, p);
                if !p.cancelled() {
                    let _ = tx.send(Msg::Cloud(v));
                }
            });
        }
        match &self.cloud {
            Some(v) if v.is_empty() => { ui.label("Tidak ada folder cloud di Mac ini."); }
            Some(v) => for a in v {
                card(ui, |ui| {
                    row(ui, |ui| {
                        ui.label(RichText::new(a.provider).strong());
                        ui.label(muted(&a.account));
                    }, |ui| { ui.label(RichText::new(human(a.tree.size)).strong()); });
                    for c in a.tree.children.iter().take(12) {
                        row(ui, |ui| { ui.label(&c.name); }, |ui| { ui.label(human(c.size)); });
                    }
                });
            },
            None => {}
        }
    }

    fn status(&mut self, ui: &mut Ui) {
        let Some(s) = &self.stat else {
            header(ui, "Kondisi Mac", "Mengumpulkan data…");
            return;
        };
        header(ui, "Kondisi Mac", &format!("{} · menyala {} jam", s.os, s.uptime / 3600));
        let issues = monitor::health(s);
        if issues.is_empty() {
            ui.label(RichText::new("Tidak ada masalah yang terdeteksi.").color(LEAF));
        }
        for (_, i) in issues {
            ui.label(RichText::new(i).color(AMBER));
        }
        ui.columns(2, |c| {
            meter(&mut c[0], "CPU", format!("{:.0}%", s.cpu), format!("{} core", s.cores), s.cpu / 100.0);
            let ram = s.mem_used as f32 / s.mem_total.max(1) as f32;
            meter(&mut c[1], "RAM", format!("{:.0}%", ram * 100.0), format!("{} dari {}, swap {}", human(s.mem_used), human(s.mem_total), human(s.swap_used)), ram);
            let used = s.disk_total - s.disk_free.min(s.disk_total);
            let disk = used as f32 / s.disk_total.max(1) as f32;
            meter(&mut c[0], "Disk", format!("{} tersisa", human(s.disk_free)), format!("{} dari {} terpakai", human(used), human(s.disk_total)), disk);
            match &s.battery {
                Some(b) => meter(&mut c[1], "Baterai", format!("{}%", b.percent), if b.charging { "Terhubung ke daya" } else { "Memakai baterai" }.into(), b.percent as f32 / 100.0 * 0.9),
                None => card(&mut c[1], |ui| {
                    ui.label("Jaringan");
                    ui.label(format!("Turun {}/dtk", human(s.rx_per_s)));
                    ui.label(muted(format!("Naik {}/dtk", human(s.tx_per_s))));
                }),
            }
        });
        if s.battery.is_some() {
            ui.label(format!("Jaringan: turun {}/dtk, naik {}/dtk", human(s.rx_per_s), human(s.tx_per_s)));
        }
        card(ui, |ui| {
            ui.label("CPU, tiga menit terakhir");
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            let pts: Vec<_> = self.cpu_history.iter().rev().enumerate()
                .map(|(i, v)| egui::pos2(r.right() - i as f32 * r.width() / 89.0, r.bottom() - v / 100.0 * r.height())).collect();
            ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, LINE));
            ui.painter().line(pts, Stroke::new(2.0, LEAF));
        });
        card(ui, |ui| {
            ui.label(RichText::new("Pemakai RAM terbesar").strong());
            for (name, cpu, mem) in &s.top {
                row(ui, |ui| { ui.label(name); }, |ui| {
                    ui.label(human(*mem));
                    ui.label(muted(format!("CPU {cpu:.0}%")));
                });
            }
        });
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let Some(target) = self.confirm.clone() else { return };
        let groups = self.targeted(&target);
        let permanent = groups.iter().any(|g| g.removal != Removal::Trash && g.items.iter().any(|i| i.selected));
        let n = groups.iter().flat_map(|g| &g.items).filter(|i| i.selected).count();
        let bytes: u64 = groups.iter().map(Group::selected).sum();
        let (mut yes, mut no) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("konfirmasi")).frame(Frame::new().fill(Color32::WHITE).corner_radius(10).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(if permanent { "Hapus permanen?" } else { "Pindahkan ke Tempat Sampah?" }).size(19.0).strong());
            ui.label(format!("{n} item, {}", human(bytes)));
            for g in groups.iter().filter(|g| g.items.iter().any(|i| i.selected)).take(6) {
                ui.add(egui::Label::new(muted(format!("• {} ({})", g.title, human(g.selected())))).truncate());
            }
            ui.label(if permanent {
                RichText::new("Tindakan ini tidak dapat dibatalkan.").color(RED)
            } else {
                muted("Anda masih bisa mengembalikannya dari Tempat Sampah.")
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                yes = primary(ui, true, if permanent { "Hapus permanen" } else { "Pindahkan" });
                no = ui.button("Batal").clicked();
            });
        });
        if yes {
            self.confirm = None;
            self.start(move |env, p, tx| {
                let r = clean::clean(env, &groups, p);
                let _ = tx.send(Msg::Cleaned(target, r));
            });
        } else if no || modal.should_close() {
            self.confirm = None;
        }
    }
}

impl eframe::App for Sapu {
    /// Also runs while the window is hidden, which keeps the menu bar item alive.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receive();
        for a in self.tray.iter().flat_map(|t| t.actions()).collect::<Vec<_>>() {
            match a {
                tray::Action::Open => {
                    self.hidden.store(false, Relaxed);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                tray::Action::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // With a menu bar item, closing the window only hides it.
        if self.tray.is_some() && !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
            self.hidden.store(true, Relaxed);
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        egui::Panel::left("nav").exact_size(196.0).resizable(false).show_separator_line(false)
            .frame(Frame::new().fill(PINE).inner_margin(12)).show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(Frame::new().fill(PAGE).inner_margin(Margin::symmetric(24, 18))).show(ui, |ui| {
            self.status_bar(ui);
            let view = self.view;
            egui::ScrollArea::vertical().id_salt(NAV.iter().position(|n| n.0 == view)).auto_shrink(false).show(ui, |ui| match view {
                View::Care => self.care(ui),
                View::Cleanup => {
                    header(ui, "Pembersihan", "Cache, log, dan sisa pekerjaan yang tidak diperlukan lagi.");
                    tabs(ui, &mut self.cleanup, CLEANUP);
                    self.module(ui, self.cleanup);
                }
                View::Protection => self.protection(ui),
                View::Performance => self.performance(ui),
                View::Apps => self.apps(ui),
                View::Clutter => {
                    header(ui, "Berkas Saya", "Temukan berkas besar, salinan ganda, dan foto yang mirip.");
                    tabs(ui, &mut self.clutter, CLUTTER);
                    self.module(ui, self.clutter);
                }
                View::Lens => self.lens(ui),
                View::Cloud => self.cloud(ui),
                View::Status => self.status(ui),
            });
        });
        let ctx = ui.ctx().clone();
        self.confirm(&ctx);
    }
}
