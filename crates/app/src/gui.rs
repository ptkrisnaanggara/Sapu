use crate::cli::Module;
use crate::look::{self, BAD, Bold, GOOD, PANEL, View, WARN, card, glass, header, hero, meter, muted, primary, row, tabs};
use crate::motion::{self, Motion, Stage};
use crate::scene::Scene;
use crate::sound::{Cue, Player};
use crate::{tray, treemap};
use eframe::egui::{self, Align, Align2, Color32, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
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

/// Its presence means sounds are off.
const MUTE_FILE: &str = "Application Support/Sapu/senyap";
/// Rows drawn per group; more would make long lists sluggish.
const ROWS: usize = 200;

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

/// What the round button does.
#[derive(Clone)]
enum Act { Scan(Vec<Module>), Care, Confirm(Target), Cancel, Apps, Updates, Home, Cloud, Permissions }

struct Cta { label: &'static str, sub: String, act: Act, enabled: bool }

fn about(m: Module) -> (&'static str, &'static str) {
    match m {
        Module::Junk => ("Sampah sistem", "Cache, log, unduhan rusak, dan sisa Xcode yang memakan ruang tanpa Anda sadari."),
        Module::Ai => ("Sampah AI", "Cache alat AI dan model lokal berukuran besar yang mungkin tidak dipakai lagi."),
        Module::Mail => ("Lampiran email", "Salinan lampiran yang tersimpan setelah dibuka di Mail. Pesannya tetap utuh."),
        Module::System => ("Cache sistem", "Cache dan log bersama di /Library. Perlu kata sandi admin untuk menghapusnya."),
        Module::Trash => ("Tempat sampah", "Lihat isinya sebelum dikosongkan untuk selamanya."),
        Module::Threats => ("Item mencurigakan", "Cari program yang diam-diam berjalan otomatis dengan pola mirip malware. Bukan pengganti antivirus."),
        Module::Privacy => ("Jejak privasi", "Riwayat, cookie, dan daftar berkas terbaru yang ditinggalkan saat Anda menjelajah."),
        Module::Leftovers => ("Sisa aplikasi", "Berkas milik aplikasi yang sudah lama dihapus."),
        Module::Large => ("Berkas besar & lama", "Berkas yang menyita tempat atau sudah setahun tidak disentuh."),
        Module::Duplicates => ("Duplikat", "Berkas dengan isi yang sama persis. Minimal satu salinan selalu disisakan."),
        Module::Similar => ("Gambar mirip", "Foto yang hampir sama, termasuk HEIC, dengan kualitas terbaik di urutan pertama."),
        Module::Downloads => ("Unduhan", "Installer, arsip, dan unduhan lama yang terlupakan."),
    }
}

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
    /// Set by the page being drawn, consumed right after.
    cta: Option<Cta>,
    motion: Motion,
    player: Player,
    muted: bool,
    /// The running job was asked for by the user, so its end deserves a sound.
    announce: bool,
}

pub fn run(env: Env) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Sapu").with_inner_size([1060.0, 720.0]).with_min_inner_size([860.0, 600.0])
            // On macOS the gradient runs under the title bar.
            .with_fullsize_content_view(true).with_title_shown(false).with_titlebar_shown(false),
        ..Default::default()
    };
    eframe::run_native("Sapu", options, Box::new(|cc| Ok(Box::new({
        // Without usable OpenGL the app falls back to flat artwork.
        let scene = cc.gl.as_ref().and_then(|gl| Scene::new(gl).map_err(|e| eprintln!("3D tidak tersedia: {e}")).ok());
        Sapu::new(env, cc.egui_ctx.clone(), scene.map(Arc::new))
    }))))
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
                ui.label(RichText::new(&g.title).bold());
                if g.safety == Safety::Review {
                    ui.label(RichText::new("perlu ditinjau").color(WARN).size(12.0));
                }
            }, |ui| {
                if ui.button(if open { "Tutup" } else { "Lihat" }).clicked() {
                    open = !open;
                    ui.data_mut(|d| d.insert_temp(id, open));
                }
                ui.label(RichText::new(human(total)).bold());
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
                ui.label(RichText::new(format!("… dan {} item lain yang lebih kecil, mengikuti pilihan grup", n - ROWS)).color(WARN));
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
    fn new(env: Env, ctx: egui::Context, scene: Option<Arc<Scene>>) -> Sapu {
        let muted = env.lib(MUTE_FILE).exists();
        look::theme(&ctx);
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
            lens: None, lens_path: vec![], cloud: None, agents: None, permissions: None, confirm: None, notice: None, failures: vec![], cta: None,
            motion: Motion::new(scene), player: Player::new(), muted, announce: false,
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
                    if r.removed > 0 {
                        self.motion.celebrate(&self.ctx);
                        self.cue(Cue::Swept);
                        self.announce = false;
                    }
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
                Msg::Done => {
                    let cancelled = self.job.take().is_some_and(|p| p.cancelled());
                    if matches!(self.notice, Some(Err(_))) {
                        self.cue(Cue::Problem);
                    } else if std::mem::take(&mut self.announce) && !cancelled {
                        self.cue(Cue::Found);
                    }
                }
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
        // Room for the window buttons that macOS draws over the content.
        ui.add_space(if cfg!(target_os = "macos") { 30.0 } else { 8.0 });
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new("Sapu").size(21.0).bold());
        });
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        for (v, name) in NAV {
            if look::nav_item(ui, *v, name, self.view == *v) && self.view != *v {
                self.view = *v;
                self.cue(Cue::Tick);
            }
        }
        if let Some(s) = &self.stat {
            let mut sound = !self.muted;
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.checkbox(&mut sound, muted("Efek suara"));
                ui.add_space(4.0);
                ui.label(muted(format!("{} tersisa", human(s.disk_free))));
                ui.label(muted(format!("CPU {:.0}%   RAM {:.0}%", s.cpu, s.mem_used as f32 / s.mem_total.max(1) as f32 * 100.0)));
            });
            if sound == self.muted {
                self.set_muted(!sound);
            }
        }
    }

    fn notice_bar(&mut self, ui: &mut Ui) {
        let mut dismiss = false;
        if let Some(n) = &self.notice {
            let (text, color) = match n { Ok(t) => (t, GOOD), Err(t) => (t, BAD) };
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
            ui.add_space(6.0);
        }
        if dismiss {
            self.notice = None;
            self.failures.clear();
        }
    }

    fn cue(&self, c: Cue) {
        if !self.muted {
            self.player.play(c);
        }
    }

    fn set_muted(&mut self, on: bool) {
        self.muted = on;
        let file = self.env.lib(MUTE_FILE);
        // Forgetting the choice at the next start is the worst that can happen here.
        let _ = if on {
            std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(&file, b""))
        } else {
            std::fs::remove_file(&file)
        };
        self.cue(Cue::Press);
    }

    fn offer(&mut self, label: &'static str, sub: String, act: Act, enabled: bool) {
        // A size of nothing is noise on a button that cannot be pressed yet.
        self.cta = Some(Cta { label, sub: if enabled { sub } else { String::new() }, act, enabled });
    }

    fn act(&mut self, a: Act) {
        self.cue(Cue::Press);
        self.announce = true;
        match a {
            Act::Scan(m) => self.scan(m),
            Act::Care => {
                self.found.clear();
                self.scan(CARE.iter().map(|c| c.0).collect());
            }
            Act::Confirm(Target::Plan) if self.env.is_real() && self.plan.as_ref().is_some_and(|p| monitor::is_app_running(&p.0)) => {
                self.notice = Some(Err("Tutup aplikasinya terlebih dahulu.".into()));
            }
            Act::Confirm(t) => self.confirm = Some(t),
            Act::Cancel => self.job.iter().for_each(|p| p.cancel()),
            Act::Apps => self.load_apps(),
            Act::Updates => self.start(|env, p, tx| { let _ = tx.send(Msg::Updates(apps::updates(&apps::list(env, p), p))); }),
            Act::Home => self.scan_disk(self.env.home.clone()),
            Act::Cloud => self.start(|env, p, tx| {
                let v = cloud::scan(env, p);
                if !p.cancelled() {
                    let _ = tx.send(Msg::Cloud(v));
                }
            }),
            Act::Permissions => self.start(|env, _, tx| { let _ = tx.send(Msg::Permissions(protection::permissions(env))); }),
        }
    }

    fn scan_disk(&mut self, root: PathBuf) {
        self.start(move |_, p, tx| {
            let n = lens::scan(&root, p);
            if !p.cancelled() {
                let _ = tx.send(Msg::Lens(n));
            }
        });
    }

    /// Explains Full Disk Access while it is missing. macOS has no prompt an app could trigger.
    fn access_card(&mut self, ui: &mut Ui) {
        if self.access != Access::Missing || self.access_hidden {
            return;
        }
        card(ui, |ui| {
            ui.label(RichText::new("Sapu belum bisa membaca semua folder").bold().color(WARN));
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
        self.access_card(ui);
        if !CARE.iter().any(|c| self.found.contains_key(&c.0)) {
            hero(ui, View::Care, "Perawatan Cerdas", "Lima pemeriksaan sekaligus: sampah sistem, sampah AI, item mencurigakan, sisa aplikasi, dan duplikat.", None);
            self.offer("Pindai", String::new(), Act::Care, true);
            return;
        }
        header(ui, "Hasil pemeriksaan", "Hanya cache dan log yang dipilih otomatis. Sisanya Anda yang memutuskan.");
        let safe = Target::Modules(vec![Module::Junk, Module::Ai]);
        let bytes: u64 = self.targeted(&safe).iter().map(Group::selected).sum();
        if bytes > 0 {
            self.offer("Bersihkan", human(bytes), Act::Confirm(safe), true);
        } else {
            self.offer("Ulangi", String::new(), Act::Care, true);
        }
        let mut go = None;
        let stage = Stage::get(ui.ctx());
        for (line, tiles) in CARE.chunks(3).enumerate() {
            ui.columns(3, |cols| {
                if let [_, _, spare] = cols && tiles.len() == 2 {
                    let (r, _) = spare.allocate_exact_size(vec2(spare.available_width(), 158.0), Sense::hover());
                    motion::object(spare, View::Care, egui::Rect::from_center_size(r.center(), egui::Vec2::splat(196.0)));
                }
                for (i, (ui, (m, title, view))) in cols.iter_mut().zip(tiles).enumerate() {
                    // Tiles rise into place one after another while their numbers count up.
                    let shown = stage.enter(0.07 * (line * 3 + i) as f32);
                    ui.set_opacity(shown);
                    ui.add_space(18.0 * (1.0 - shown));
                    let found = self.found.get(m).map(|g| (g.iter().map(Group::reclaimable).sum::<u64>(), g.iter().map(|g| g.items.len()).sum::<usize>()));
                    card(ui, |ui| {
                        ui.set_height(134.0);
                        let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                        ui.painter().rect_filled(r, 10.0, view.skin().accent);
                        look::icon(ui.painter(), *view, r.center(), 8.5, Color32::WHITE, 1.6);
                        ui.label(*title);
                        let (text, color) = match found {
                            None => ("Dilewati".to_owned(), WARN),
                            Some((_, 0)) => ("Bersih".to_owned(), GOOD),
                            Some((_, n)) if *m == Module::Threats => (format!("{n} temuan"), WARN),
                            Some((size, _)) => (human((size as f64 * shown as f64) as u64), Color32::WHITE),
                        };
                        ui.label(RichText::new(text).size(22.0).color(color).bold());
                        // Columns stretch buttons; a horizontal layout keeps their natural width.
                        ui.horizontal(|ui| {
                            if found.is_some_and(|f| f.1 > 0) && ui.button("Tinjau").clicked() {
                                go = Some((*m, *view));
                            }
                        });
                    });
                }
            });
        }
        if let Some((m, view)) = go {
            self.view = view;
            match m {
                Module::Junk | Module::Ai => self.cleanup = m,
                Module::Threats => self.protection = ProtectionTab::Threats,
                Module::Leftovers => self.apps_tab = AppsTab::Leftovers,
                _ => self.clutter = m,
            }
        }
        if let Some(s) = &self.stat {
            for (_, w) in monitor::health(s) {
                ui.label(RichText::new(w).color(WARN));
            }
        }
    }

    /// Introduction, results and main button for one module.
    fn module(&mut self, ui: &mut Ui, m: Module) {
        if self.access == Access::Missing && [Module::Mail, Module::Trash, Module::Privacy].contains(&m) {
            self.access_hidden = false;
            self.access_card(ui);
        }
        let (title, detail) = about(m);
        let Some(groups) = self.found.get(&m) else {
            hero(ui, self.view, title, detail, None);
            self.offer("Pindai", String::new(), Act::Scan(vec![m]), true);
            return;
        };
        if groups.is_empty() {
            hero(ui, self.view, "Semuanya rapi", "Tidak ada yang ditemukan di sini.", None);
            self.offer("Ulangi", String::new(), Act::Scan(vec![m]), true);
            return;
        }
        let (n, bytes) = groups.iter().flat_map(|g| &g.items).filter(|i| i.selected).fold((0, 0), |a, i| (a.0 + 1, a.1 + i.size));
        let total: u64 = groups.iter().map(Group::reclaimable).sum();
        let mut again = false;
        row(ui, |ui| {
            let found = if m == Module::Threats { format!("{} item", groups.iter().map(|g| g.items.len()).sum::<usize>()) } else { human(total) };
            ui.label(RichText::new(found).size(25.0).bold());
            ui.label(muted(if n == 0 { "ditemukan. Centang yang ingin dibuang.".to_owned() } else { format!("ditemukan, {n} item dipilih") }));
        }, |ui| again = ui.button("Pindai ulang").clicked());
        ui.add_space(4.0);
        let label = if [Module::Trash, Module::System].contains(&m) { "Hapus" } else { "Buang" };
        self.offer(label, human(bytes), Act::Confirm(Target::Modules(vec![m])), n > 0);
        if let Some(g) = self.found.get_mut(&m) {
            ui.push_id(m, |ui| group_list(ui, &self.env, g));
        }
        if again {
            self.scan(vec![m]);
        }
    }

    fn protection(&mut self, ui: &mut Ui) {
        match self.protection {
            ProtectionTab::Threats => self.module(ui, Module::Threats),
            ProtectionTab::Privacy => self.module(ui, Module::Privacy),
            ProtectionTab::Permissions => {
                let idle = self.job.is_none();
                if self.permissions.is_none() {
                    hero(ui, View::Protection, "Izin aplikasi", "Lihat aplikasi mana yang boleh memakai kamera, mikrofon, dan folder Anda, lalu cabut yang tidak perlu.", None);
                }
                self.offer(if self.permissions.is_none() { "Lihat" } else { "Ulangi" }, String::new(), Act::Permissions, true);
                let mut reset = None;
                match &self.permissions {
                    Some(Err(e)) => { ui.colored_label(BAD, e); }
                    Some(Ok(v)) if v.is_empty() => { ui.label("Belum ada izin yang tercatat."); }
                    Some(Ok(v)) => for x in v {
                        card(ui, |ui| row(ui, |ui| {
                            ui.label(RichText::new(protection::service_title(&x.service)).bold());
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
        look::header_with_object(ui, View::Performance, "Performa", "Atur yang berjalan otomatis dan jalankan tugas perawatan bila ada gejala.");
        let idle = self.job.is_none();
        if self.agents.is_none() && idle {
            self.agents = Some(vec![]); // one attempt per visit, even if it fails
            self.load_agents();
        }
        row(ui, |ui| { ui.label(RichText::new("Berjalan otomatis").size(17.0).bold()); }, |ui| {
            if ui.button("Buka pengaturan Login Items").clicked() && let Err(e) = performance::open_login_settings(&self.env) {
                self.notice = Some(Err(e));
            }
        });
        if self.agents.as_ref().is_some_and(Vec::is_empty) {
            ui.label(muted("Tidak ada item pihak ketiga."));
        }
        let mut toggle = None;
        for a in self.agents.iter().flatten() {
            card(ui, |ui| {
                row(ui, |ui| {
                    ui.label(RichText::new(&a.label).bold());
                    if a.program_missing {
                        ui.label(RichText::new("program hilang").color(WARN).size(12.0));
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
        ui.label(RichText::new("Tugas perawatan").bold().size(17.0));
        for t in TASKS {
            card(ui, |ui| {
                let mut go = false;
                row(ui, |ui| { ui.label(RichText::new(t.title).bold()); }, |ui| {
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
        let idle = self.job.is_none();
        match self.apps_tab {
            AppsTab::Leftovers => self.module(ui, Module::Leftovers),
            AppsTab::Updates => {
                if self.updates.is_none() {
                    hero(ui, View::Apps, "Pembaruan aplikasi", "Bertanya ke server tiap pembuat aplikasi yang memakai Sparkle. Tanda tangan diperiksa sebelum dipasang, dan versi lama masuk Tempat Sampah.", None);
                }
                self.offer(if self.updates.is_none() { "Periksa" } else { "Ulangi" }, String::new(), Act::Updates, true);
                let mut install = None;
                match &self.updates {
                    Some(u) if u.is_empty() => { hero(ui, View::Apps, "Tidak ada pembaruan", "Semua aplikasi yang bisa diperiksa sudah memakai versi terbaru.", None); }
                    Some(u) => for x in u {
                        card(ui, |ui| row(ui, |ui| {
                            ui.label(RichText::new(&x.app.name).bold());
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
                    let mut back = false;
                    let bytes: u64 = groups.iter().map(Group::selected).sum();
                    row(ui, |ui| { ui.label(RichText::new(format!("Hapus {}", app.name)).size(25.0).bold()); }, |ui| back = ui.button("Kembali").clicked());
                    ui.label(muted("Tinjau berkas yang ikut dibuang."));
                    group_list(ui, &self.env, groups);
                    self.offer("Hapus", human(bytes), Act::Confirm(Target::Plan), bytes > 0);
                    if back {
                        self.plan = None;
                    }
                    return;
                }
                let Some(total) = self.apps.as_ref().map(|a| a.iter().map(|a| a.size).sum::<u64>()) else {
                    hero(ui, View::Apps, "Hapus aplikasi", "Buang aplikasi beserta cache, pengaturan, dan data yang biasanya tertinggal.", None);
                    self.offer("Pindai", String::new(), Act::Apps, true);
                    return;
                };
                self.offer("Ulangi", String::new(), Act::Apps, true);
                row(ui, |ui| {
                    ui.label(RichText::new(human(total)).size(25.0).bold());
                    ui.label(muted(format!("dipakai {} aplikasi", self.apps.as_ref().map_or(0, Vec::len))));
                }, |ui| { ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Cari aplikasi").desired_width(200.0)); });
                let (q, mut pick) = (self.filter.to_lowercase(), None);
                for a in self.apps.iter().flatten().filter(|a| a.name.to_lowercase().contains(&q)) {
                    card(ui, |ui| row(ui, |ui| {
                        ui.label(RichText::new(&a.name).bold());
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
        let idle = self.job.is_none();
        let mut whole = false;
        if self.lens.is_none() {
            ui.vertical_centered(|ui| whole = ui.button("Pindai seluruh disk").clicked());
            hero(ui, View::Lens, "Peta Disk", "Lihat folder mana yang paling memenuhi disk, masuk ke dalamnya, lalu buang yang tidak perlu.", None);
            self.offer("Pindai", "folder home".into(), Act::Home, true);
        } else {
            let mut again = false;
            row(ui, |ui| { ui.label(RichText::new("Peta Disk").size(25.0).bold()); }, |ui| {
                whole = ui.button("Pindai seluruh disk").clicked();
                again = ui.button("Pindai folder home").clicked();
                if !self.lens_picked.is_empty() && ui.button("Batalkan pilihan").clicked() {
                    self.lens_picked.clear();
                }
            });
            if again {
                self.scan_disk(self.env.home.clone());
            }
            let g = &self.targeted(&Target::Lens)[0];
            self.offer("Buang", human(g.total()), Act::Confirm(Target::Lens), !g.items.is_empty());
        }
        if whole {
            self.scan_disk(self.env.root.clone());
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
            ui.label(RichText::new(human(node.size)).bold());
        });
        if node.denied {
            ui.colored_label(WARN, "Folder ini tidak dapat dibaca. Beri Sapu izin Full Disk Access.");
        }

        if self.lens_refusals.as_ref().is_none_or(|r| r.0 != node.path) {
            let why = node.children.iter().map(|c| safety::check_manual(&self.env, &c.path).err().map(|e| e.to_string())).collect();
            self.lens_refusals = Some((node.path.clone(), why));
        }
        let refusals = &self.lens_refusals.as_ref().unwrap().1;

        let full = ui.available_rect_before_wrap();
        let full = egui::Rect::from_min_size(full.min, vec2(full.width(), full.height().max(220.0)));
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
            // Folders are violet, files are grey; larger entries are darker.
            let t = 1.0 - (i as f32 / 12.0).min(1.0);
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
            let fill = if enter { Color32::from_rgb(mix(118, 92), mix(92, 58), mix(214, 190)) } else { Color32::from_rgb(mix(98, 78), mix(100, 80), mix(136, 116)) };
            ui.painter().rect_filled(r, 8.0, if resp.hovered() { fill.lerp_to_gamma(Color32::WHITE, 0.12) } else { fill });
            if r.width() > 64.0 && r.height() > 38.0 {
                let p = ui.painter().with_clip_rect(r.shrink(6.0));
                let ink = Color32::WHITE;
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
        if self.cloud.as_ref().is_none_or(Vec::is_empty) {
            let (title, text) = if self.cloud.is_none() {
                ("Cloud", "Lihat ruang yang dipakai iCloud Drive, Google Drive, OneDrive, dan Dropbox di Mac ini.")
            } else {
                ("Tidak ada folder cloud", "Tidak ditemukan folder layanan cloud di Mac ini.")
            };
            hero(ui, View::Cloud, title, text, None);
        } else {
            header(ui, "Cloud", "Hanya baca: menghapus dari folder ini juga menghapus berkas di cloud.");
        }
        self.offer(if self.cloud.is_none() { "Pindai" } else { "Ulangi" }, String::new(), Act::Cloud, true);
        for a in self.cloud.iter().flatten() {
            card(ui, |ui| {
                row(ui, |ui| {
                    ui.label(RichText::new(a.provider).bold());
                    ui.label(muted(&a.account));
                }, |ui| { ui.label(RichText::new(human(a.tree.size)).bold()); });
                for c in a.tree.children.iter().take(12) {
                    row(ui, |ui| { ui.label(&c.name); }, |ui| { ui.label(human(c.size)); });
                }
            });
        }
    }

    fn status(&mut self, ui: &mut Ui) {
        let Some(s) = &self.stat else {
            header(ui, "Kondisi Mac", "Mengumpulkan data…");
            return;
        };
        look::header_with_object(ui, View::Status, "Kondisi Mac", &format!("{} · menyala {} jam", s.os, s.uptime / 3600));
        let issues = monitor::health(s);
        if issues.is_empty() {
            ui.label(RichText::new("Tidak ada masalah yang terdeteksi.").color(GOOD));
        }
        for (_, i) in issues {
            ui.label(RichText::new(i).color(WARN));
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
            ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, glass(60)));
            ui.painter().line(pts, Stroke::new(2.0, GOOD));
        });
        card(ui, |ui| {
            ui.label(RichText::new("Pemakai RAM terbesar").bold());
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
        let modal = egui::Modal::new(egui::Id::unique("konfirmasi")).frame(Frame::new().fill(PANEL).stroke(Stroke::new(1.0, glass(40))).corner_radius(16).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(if permanent { "Hapus permanen?" } else { "Pindahkan ke Tempat Sampah?" }).size(19.0).bold());
            ui.label(format!("{n} item, {}", human(bytes)));
            for g in groups.iter().filter(|g| g.items.iter().any(|i| i.selected)).take(6) {
                ui.add(egui::Label::new(muted(format!("• {} ({})", g.title, human(g.selected())))).truncate());
            }
            ui.label(if permanent {
                RichText::new("Tindakan ini tidak dapat dibatalkan.").color(BAD)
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
        let ctx = ui.ctx().clone();
        let view = self.view;
        look::background(&ctx, ui.painter(), ui.max_rect(), &view.skin());
        egui::Panel::left("nav").exact_size(206.0).resizable(false).show_separator_line(false)
            .frame(Frame::new().fill(Color32::from_black_alpha(54)).inner_margin(12)).show(ui, |ui| self.sidebar(ui));

        // The status page keeps updating during a job; the others show its progress.
        let job = self.job.clone().filter(|_| view != View::Status);
        let page = egui::Id::unique((view as u8, self.cleanup, self.clutter, self.protection as u8, self.apps_tab as u8, job.is_some(), self.found.len(), self.plan.is_some(), &self.lens_path)).value();
        self.motion.frame(&ctx, view, page, job.is_some());
        let spin = job.is_some().then(|| Stage::get(&ctx).clock);
        let top = if cfg!(target_os = "macos") { 34 } else { 18 };
        egui::CentralPanel::default().frame(Frame::new().inner_margin(Margin { left: 24, right: 24, top, bottom: 14 })).show(ui, |ui| {
            let full = ui.max_rect();
            let dock = if job.is_some() || !matches!(view, View::Status | View::Performance) { 122.0 } else { 0.0 };
            let mut page = ui.new_child(egui::UiBuilder::new().max_rect(full.with_max_y(full.bottom() - dock)));
            page.set_opacity(0.25 + 0.75 * Stage::get(&ctx).enter(0.0));
            self.cta = None;
            if let Some(p) = &job {
                hero(&mut page, view, &p.stage(), &format!("{} berkas diperiksa", p.files()), spin);
                self.offer(if p.cancelled() { "Berhenti…" } else { "Batal" }, String::new(), Act::Cancel, !p.cancelled());
            } else {
                self.notice_bar(&mut page);
                match view {
                    View::Cleanup => tabs(&mut page, &mut self.cleanup, CLEANUP),
                    View::Protection => tabs(&mut page, &mut self.protection, &[(ProtectionTab::Threats, "Item mencurigakan"), (ProtectionTab::Privacy, "Jejak privasi"), (ProtectionTab::Permissions, "Izin aplikasi")]),
                    View::Apps => tabs(&mut page, &mut self.apps_tab, &[(AppsTab::Uninstall, "Hapus aplikasi"), (AppsTab::Updates, "Pembaruan"), (AppsTab::Leftovers, "Sisa aplikasi")]),
                    View::Clutter => tabs(&mut page, &mut self.clutter, CLUTTER),
                    _ => {}
                }
                egui::ScrollArea::vertical().id_salt(NAV.iter().position(|n| n.0 == view)).auto_shrink(false).show(&mut page, |ui| match view {
                    View::Care => self.care(ui),
                    View::Cleanup => self.module(ui, self.cleanup),
                    View::Protection => self.protection(ui),
                    View::Performance => self.performance(ui),
                    View::Apps => self.apps(ui),
                    View::Clutter => self.module(ui, self.clutter),
                    View::Lens => self.lens(ui),
                    View::Cloud => self.cloud(ui),
                    View::Status => self.status(ui),
                });
            }
            if let Some(c) = self.cta.take() {
                let at = egui::pos2(full.center().x, full.bottom() - 52.0);
                if look::round_button(ui, at, view, c.label, &c.sub, c.enabled, spin).clicked() {
                    self.act(c.act);
                }
            }
            self.motion.confetti(&ctx, egui::pos2(full.center().x, full.bottom() - 60.0));
        });
        self.confirm(&ctx);
    }
}
