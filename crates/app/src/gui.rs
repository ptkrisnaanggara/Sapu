use crate::cli::Module;
use crate::login;
use crate::look::{self, BAD, Bold, GOOD, HUES, PANEL, View, WARN, badge, card, glass, hero, muted, primary, row, summary, tabs};
use crate::motion::{self, Motion, Stage};
use crate::scene::{Object, Scene};
use crate::sound::{Cue, Player};
use crate::{bubbles, tray};
use eframe::egui::{self, Align, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use sapu_core::access::Access;
use sapu_core::apps::{App as Installed, Update};
use sapu_core::cloud::Account;
use sapu_core::homebrew::Package;
use sapu_core::lang::t;
use sapu_core::lens::Node;
use sapu_core::monitor::Snapshot;
use sapu_core::performance::{Agent, Freeing, TASKS};
use sapu_core::protection::Permission;
use sapu_core::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

mod menu;
mod pages;
mod settings;
mod tour;
mod trend;

/// Its presence means sounds are off.
const MUTE_FILE: &str = "Application Support/Sapu/senyap";
/// Rows drawn per group; more would make long lists sluggish.
const ROWS: usize = 200;

const NAV: [View; 11] = [View::Care, View::Cleanup, View::Protection, View::Performance, View::Apps, View::Clutter, View::Lens, View::Cloud, View::Status, View::Settings, View::About];
const CARE: [(Module, View); 5] = [
    (Module::Junk, View::Cleanup),
    (Module::Ai, View::Cleanup),
    (Module::Threats, View::Protection),
    (Module::Leftovers, View::Apps),
    (Module::Duplicates, View::Clutter),
];

#[derive(Clone, Copy, PartialEq)]
enum ProtectionTab { Threats, Privacy, Permissions }
#[derive(Clone, Copy, PartialEq)]
enum AboutTab { Sapu, Terms, Privacy, Licenses }
#[derive(Clone, Copy, PartialEq)]
enum AppsTab { Uninstall, Updates, Leftovers }
#[derive(Clone, Copy, PartialEq)]
enum LensTab { Map, Trend }

/// What a pending removal applies to.
#[derive(Clone, PartialEq)]
enum Target { Modules(Vec<Module>), Plan, Lens, Cloud }

/// What the round button does.
#[derive(Clone)]
enum Act { Scan(Vec<Module>), Care, Confirm(Target), Cancel, Apps, LeavePlan, Updates, Home, Disk, ClearPicks, History, Cloud, Permissions, Measure }

struct Cta { label: &'static str, sub: String, act: Act, enabled: bool }

/// Name, introduction and 3D object of a module.
fn about(m: Module) -> (&'static str, &'static str, Object) {
    match m {
        Module::Junk => (t("Sampah sistem", "System junk"), t("Cache, log, unduhan rusak, dan sisa Xcode yang memakan ruang tanpa Anda sadari.", "Caches, logs, broken downloads and Xcode leftovers that quietly take up space."), Object::Bin),
        Module::Ai => (t("Sampah AI", "AI junk"), t("Cache alat AI dan model lokal berukuran besar yang mungkin tidak dipakai lagi.", "AI tool caches and large local models you may no longer use."), Object::Chip),
        Module::Mail => (t("Lampiran email", "Mail attachments"), t("Salinan lampiran yang tersimpan setelah dibuka di Mail. Pesannya tetap utuh.", "Copies kept after you open attachments in Mail. The messages stay intact."), Object::Envelope),
        Module::System => (t("Cache sistem", "System caches"), t("Cache dan log bersama di /Library. Perlu kata sandi admin untuk menghapusnya.", "Shared caches and logs in /Library. Removing them needs the admin password."), Object::Gauge),
        Module::Trash => (t("Tempat sampah", "Trash"), t("Lihat isinya sebelum dikosongkan untuk selamanya.", "See what is inside before emptying it for good."), Object::Bin),
        Module::Threats => (t("Item mencurigakan", "Suspicious items"), t("Cari program yang diam-diam berjalan otomatis dengan pola mirip malware. Bukan pengganti antivirus.", "Finds programs that quietly start by themselves and look like malware. Not a replacement for an antivirus."), Object::Shield),
        Module::Privacy => (t("Jejak privasi", "Privacy traces"), t("Riwayat, cookie, dan daftar berkas terbaru yang ditinggalkan saat Anda menjelajah.", "History, cookies and recent file lists left behind as you browse."), Object::Shield),
        Module::Leftovers => (t("Sisa aplikasi", "App leftovers"), t("Berkas milik aplikasi yang sudah lama dihapus.", "Files of apps that were removed long ago."), Object::Tiles),
        Module::Large => (t("Besar & lama", "Large & old"), t("Berkas yang menyita tempat atau sudah setahun tidak disentuh.", "Files that take up a lot of space or were not touched for a year."), Object::Folder),
        Module::Duplicates => (t("Duplikat", "Duplicates"), t("Berkas dengan isi yang sama persis. Minimal satu salinan selalu disisakan.", "Files with exactly the same contents. At least one copy always stays."), Object::Copies),
        Module::Similar => (t("Gambar mirip", "Similar images"), t("Foto yang hampir sama, termasuk HEIC, dengan kualitas terbaik di urutan pertama.", "Photos that look almost the same, HEIC included, best quality first."), Object::Photos),
        Module::Projects => (t("Proyek lama", "Old projects"), t("node_modules, target, build, dan sejenisnya di proyek yang sudah sebulan lebih tidak diubah.", "node_modules, target, build and the like in projects unchanged for over a month."), Object::Tiles),
        Module::Downloads => (t("Unduhan", "Downloads"), t("Installer, arsip, dan unduhan lama yang terlupakan.", "Forgotten installers, archives and old downloads."), Object::Folder),
    }
}

enum Msg {
    Groups(Module, Vec<Group>),
    Apps(Vec<Installed>),
    Plan(Installed, Vec<Group>),
    Updates(Vec<Update>),
    Installed(Update, Result<String, String>),
    Lens(Option<Node>),
    Cloud(Vec<Account>, Vec<Group>),
    Agents(Vec<Agent>),
    Permissions(Result<Vec<Permission>, String>),
    Notice(Result<String, String>),
    Cleaned(Target, clean::Report),
    Brew(Result<Vec<Package>, String>),
    Upgraded(Package, Result<(), String>),
    Restored(usize, Vec<(PathBuf, String)>),
    /// Chosen to never be touched.
    Except(PathBuf),
    /// Newest version of Sapu, and whether the user asked for it.
    Latest(Result<String, String>, bool),
    /// Found by a scheduled scan.
    Quiet(Vec<(Module, Vec<Group>)>),
    /// Sizes of folders, and whether the user is waiting for them. `None` if it was cancelled.
    Measured(Option<sapu_core::trend::Sizes>, bool),
    /// The new Sapu is in place and waits for this one to quit.
    Replaced(PathBuf),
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
    lens_tab: LensTab,
    about_tab: AboutTab,
    job: Option<Arc<Progress>>,
    found: HashMap<Module, Vec<Group>>,
    apps: Option<Vec<Installed>>,
    filter: String,
    plan: Option<(Installed, Vec<Group>)>,
    updates: Option<Vec<Update>>,
    brew: Vec<Package>,
    settings: sapu_core::settings::Settings,
    settings_tab: settings::Tab,
    /// Read again whenever something was removed or put back.
    history: Option<Vec<history::Batch>>,
    newest: Option<String>,
    trend: sapu_core::trend::Trend,
    /// Days the disk history looks back.
    trend_days: u64,
    /// When free space was last written down.
    noted: Option<std::time::Instant>,
    /// A measurement runs in the background.
    measuring: bool,
    started: std::time::Instant,
    /// The notice tells of files that can be put back.
    undo: bool,
    lens: Option<Node>,
    lens_path: Vec<usize>,
    /// Folder to open once the map is there.
    lens_goal: Option<PathBuf>,
    /// Chosen in the disk map, with sizes. Survives moving between folders.
    lens_picked: BTreeMap<PathBuf, u64>,
    /// For the folder on screen: why each child cannot be removed, if so.
    lens_refusals: Option<(PathBuf, Vec<Option<String>>)>,
    access: Access,
    access_hidden: bool,
    tray: Option<tray::Tray>,
    menu: menu::Shared,
    /// Woken early when the panel opens.
    sampler: std::thread::Thread,
    alerts: monitor::Alerts,
    /// Window closed into the menu bar; the monitor thread slows down meanwhile.
    hidden: Arc<AtomicBool>,
    window_hidden: bool,
    /// Pictures of the menu bar panel are taken inside the main window.
    preview: Option<Option<menu::Tab>>,
    quitting: bool,
    cloud: Option<Vec<Account>>,
    /// Files whose copy on this Mac is not needed.
    offload: Vec<Group>,
    agents: Option<Vec<Agent>>,
    permissions: Option<Result<Vec<Permission>, String>>,
    confirm: Option<Target>,
    notice: Option<Result<String, String>>,
    failures: Vec<(PathBuf, String)>,
    /// Set by the page being drawn, consumed right after.
    cta: Option<Cta>,
    /// Extra toolbar buttons of the page, drawn with the next frame.
    tools: Vec<(&'static str, Act)>,
    /// App icons read so far; `None` for apps without a readable one.
    icons: HashMap<PathBuf, Option<egui::TextureHandle>>,
    tour: Option<tour::Tour>,
    motion: Motion,
    player: Player,
    muted: bool,
    /// The running job was asked for by the user, so its end deserves a sound.
    announce: bool,
}

pub fn run(env: Env, at_login: bool) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Sapu").with_inner_size([1060.0, 720.0]).with_min_inner_size([900.0, 640.0])
            // On macOS the gradient runs under the title bar.
            .with_fullsize_content_view(true).with_title_shown(false).with_titlebar_shown(false)
            // An empty icon keeps the one from the app bundle; otherwise eframe puts its own in the Dock.
            .with_icon(egui::IconData::default())
            // Chooses a surface with transparency, which the panel's round corners need.
            .with_transparent(true),
        ..Default::default()
    };
    eframe::run_native("Sapu", options, Box::new(|cc| Ok(Box::new({
        // Without usable OpenGL the app falls back to flat artwork.
        let scene = cc.gl.as_ref().and_then(|gl| Scene::new(gl));
        Sapu::new(env, cc.egui_ctx.clone(), scene.map(Arc::new), at_login || tray::opened_at_login())
    }))))
}

fn reveal(path: &std::path::Path) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status();
    }
}

impl Sapu {
    fn new(env: Env, ctx: egui::Context, scene: Option<Arc<Scene>>, at_login: bool) -> Sapu {
        let muted = env.lib(MUTE_FILE).exists();
        look::theme(&ctx);
        let (tx, rx) = channel();
        let (stat_tx, stats) = channel();
        let c = ctx.clone();
        let hidden = Arc::new(AtomicBool::new(false));
        let slow = hidden.clone();
        let sampler = std::thread::spawn(move || {
            let Ok(mut m) = monitor::Monitor::new() else { return };
            loop {
                std::thread::park_timeout(Duration::from_secs(if slow.load(Relaxed) { 10 } else { 2 }));
                if stat_tx.send(m.sample()).is_err() {
                    return;
                }
                c.request_repaint();
            }
        }).thread().clone();
        // The main window itself covers its whole area.
        ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(false));
        let (access, tray) = (access::full_disk(&env), tray::Tray::new(&ctx));
        login::apply_default(&env);
        // Nobody asked for a window at login. Without a menu bar icon it would be out of reach, though.
        let window_hidden = at_login && tray.is_some();
        if window_hidden {
            tray::in_dock(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let menu = Arc::new(std::sync::Mutex::new(menu::Menu::new(env.clone(), access, muted)));
        let mut settings = sapu_core::settings::Settings::load(&env);
        let mut notice = None;
        if settings.version != env!("CARGO_PKG_VERSION") {
            if !settings.version.is_empty() {
                let done = tf!("Sapu diperbarui ke {}.", "Sapu was updated to {}.", env!("CARGO_PKG_VERSION"));
                // macOS ties the permission to the exact program, since Sapu has no Apple certificate.
                notice = Some(Ok(if access == Access::Missing { format!("{done} {}", t("Izin Full Disk Access perlu diberikan lagi: hapus Sapu dari daftarnya dengan tombol −, lalu tambahkan kembali.", "Full Disk Access has to be given again: take Sapu off the list with the − button, then add it back.")) } else { done }));
            }
            settings.version = env!("CARGO_PKG_VERSION").into();
            // Failing only means that the notice shows once more.
            let _ = settings.save(&env);
        }
        Sapu {
            trend: sapu_core::trend::Trend::load(&env), trend_days: 7, noted: None, measuring: false, lens_tab: LensTab::Map, lens_goal: None, offload: vec![],
            brew: vec![], settings, settings_tab: settings::Tab::General, history: None, newest: None, started: std::time::Instant::now(), undo: false,
            menu, sampler, lens_picked: BTreeMap::new(), lens_refusals: None, access, access_hidden: false, tray, alerts: Default::default(), hidden, window_hidden, preview: None, quitting: false,
            ctx, tx, rx, stats, stat: None, cpu_history: vec![], view: View::Care,
            cleanup: Module::Junk, clutter: Module::Large, protection: ProtectionTab::Threats, apps_tab: AppsTab::Uninstall, about_tab: AboutTab::Sapu,
            job: None, found: HashMap::new(), apps: None, filter: String::new(), plan: None, updates: None,
            lens: None, lens_path: vec![], cloud: None, agents: None, permissions: None, confirm: None, notice, failures: vec![], cta: None, tools: vec![], icons: HashMap::new(),
            tour: tour::Tour::requested(&env),
            motion: Motion::new(scene), player: Player::new(), muted, announce: false, env,
        }
    }

    /// Runs work off the UI thread. One job at a time keeps results and progress unambiguous.
    fn start(&mut self, work: impl FnOnce(&Env, &Progress, &Sender<Msg>) + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        let p = Arc::new(Progress::default());
        self.job = Some(p.clone());
        self.undo = false;
        self.notice = None;
        self.failures.clear();
        let (env, tx, ctx) = (self.env.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // A panicking scanner must not leave the window stuck in its busy state.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&env, &p, &tx)));
            if r.is_err() {
                let _ = tx.send(Msg::Notice(Err(t("Terjadi kesalahan internal; pekerjaan dihentikan.", "An internal error occurred; the job was stopped.").into())));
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
                t.update(&s, self.menu.lock().unwrap().percent);
                for text in self.alerts.update(&monitor::health(&s), std::time::Instant::now()) {
                    std::thread::spawn(move || monitor::notify(&text));
                }
            }
            if self.access == Access::Missing {
                self.access = access::full_disk(&self.env);
            }
            {
                let mut m = self.menu.lock().unwrap();
                m.push(&s);
                m.access = self.access;
            }
            for id in [menu::main_id(), menu::side_id()] {
                self.ctx.request_repaint_of(id);
            }
            self.stat = Some(s);
            self.keep_time();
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
                        self.notice = Some(Err(t("Folder tidak dapat dibaca.", "The folder cannot be read.").into()));
                    }
                    self.lens = n;
                    self.lens_path.clear();
                    self.lens_picked.clear();
                    self.lens_refusals = None;
                    if let (Some(goal), Some(root)) = (self.lens_goal.take(), &self.lens) {
                        self.lens_path = lens::locate(root, &goal);
                    }
                }
                Msg::Cloud(c, g) => (self.cloud, self.offload) = (Some(c), g),
                Msg::Measured(s, asked) => self.measured(s, asked),
                Msg::Replaced(app) => match release::reopen_after_quit(&app) {
                    Ok(()) => self.quit(&self.ctx.clone()),
                    Err(e) => self.notice = Some(Err(tf!("Versi baru sudah terpasang. Keluar dari Sapu, lalu buka lagi. ({e})", "The new version is installed. Quit Sapu and open it again. ({e})"))),
                },
                Msg::Agents(a) => self.agents = Some(a),
                Msg::Permissions(p) => self.permissions = Some(p),
                Msg::Notice(n) => self.notice = Some(n),
                Msg::Cleaned(target, r) => {
                    let how = if target == Target::Cloud { t("dilepas dari Mac ini. Berkasnya tetap ada di iCloud.", "taken off this Mac. The files are still in iCloud.") } else if r.trashed { t("dipindahkan ke Tempat Sampah. Kosongkan untuk membebaskan ruang.", "moved to the Trash. Empty it to free up the space.") } else { t("dihapus permanen.", "permanently removed.") };
                    self.notice = Some(if r.removed == 0 {
                        Err(if target == Target::Cloud { t("Tidak ada berkas yang dilepas.", "No files were taken off this Mac.") } else { t("Tidak ada item yang dihapus.", "Nothing was removed.") }.into())
                    } else {
                        Ok(if r.removed == 1 { format!("1 item ({}) {how}", human(r.bytes)) } else { tf!("{} item ({}) {how}", "{} items ({}) {how}", r.removed, human(r.bytes)) })
                    });
                    if r.removed > 0 {
                        self.undo = r.trashed;
                        self.motion.celebrate(&self.ctx);
                        self.cue(Cue::Swept);
                        self.announce = false;
                    }
                    self.failures = r.failed;
                    if target == Target::Cloud {
                        self.offloaded(&r.offloaded);
                        continue;
                    }
                    // Drop what is gone; everything else stays reviewable.
                    let prune = |gs: &mut Vec<Group>| {
                        for g in gs.iter_mut() {
                            g.items.retain(|i| i.path.symlink_metadata().is_ok());
                        }
                        gs.retain(|g| g.items.len() > g.keep_one as usize);
                    };
                    self.found.values_mut().for_each(prune);
                    if target == Target::Plan {
                        // An app that could not be removed stays open for review.
                        self.plan = self.plan.take().filter(|p| p.0.path.exists());
                        self.plan.iter_mut().for_each(|p| prune(&mut p.1));
                        if let Some(a) = &mut self.apps {
                            a.retain(|a| a.path.exists());
                        }
                    }
                    self.found.remove(&Module::Trash);
                    // Broken login items may be among what is gone.
                    self.agents = None;
                    self.history = None;
                    self.prune_lens();
                }
                Msg::Brew(Ok(v)) => self.brew = v,
                Msg::Brew(Err(e)) => self.notice = Some(Err(format!("Homebrew: {e}"))),
                Msg::Upgraded(p, r) => {
                    if r.is_ok() {
                        self.brew.retain(|x| *x != p);
                    }
                    self.notice = Some(r.map(|_| tf!("{} diperbarui ke {}.", "{} was updated to {}.", p.name, p.latest)).map_err(|e| format!("{}: {e}", p.name)));
                }
                Msg::Restored(n, failed) => {
                    self.notice = Some(if n == 0 { Err(t("Tidak ada yang dikembalikan.", "Nothing was put back.").into()) } else { Ok(tf!("{n} item dikembalikan ke tempat asalnya.", "{n} items are back in their place.")) });
                    self.failures = failed;
                    self.history = None;
                    self.found.remove(&Module::Trash);
                }
                Msg::Except(path) => self.except(&path, true),
                Msg::Latest(r, asked) => self.latest(r, asked),
                Msg::Quiet(r) => self.quiet(r),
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

    fn targeted(&self, target: &Target) -> Vec<Group> {
        match target {
            Target::Modules(ms) => ms.iter().filter_map(|m| self.found.get(m)).flatten().cloned().collect(),
            Target::Lens => {
                let mut g = Group::new(t("Dipilih dari Peta Disk", "Chosen in the Disk Map"), "", Safety::Safe);
                g.manual = true;
                for (p, size) in &self.lens_picked {
                    // A folder already covers everything chosen inside it.
                    if !p.ancestors().skip(1).any(|a| self.lens_picked.contains_key(a)) {
                        g.push(p.clone(), *size, "");
                    }
                }
                vec![g]
            }
            Target::Cloud => self.offload.clone(),
            Target::Plan => self.plan.iter().flat_map(|p| p.1.clone()).collect(),
        }
    }

    fn cue(&self, c: Cue) {
        if !self.muted {
            self.player.play(c);
        }
    }

    fn set_muted(&mut self, on: bool) {
        self.muted = on;
        self.menu.lock().unwrap().muted = on;
        let file = self.env.lib(MUTE_FILE);
        // Forgetting the choice at the next start is the worst that can happen here.
        let _ = if on {
            std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(&file, b""))
        } else {
            std::fs::remove_file(&file)
        };
        self.cue(Cue::Press);
    }

    /// Results hold text in the language they were found in, so switching starts them over.
    fn set_english(&mut self, on: bool) {
        lang::set_english(on);
        crate::language::remember(&self.env, on);
        self.found.clear();
        (self.cloud, self.offload) = (None, vec![]);
        self.brew.clear();
        (self.plan, self.updates, self.agents, self.permissions) = (None, None, None, None);
        (self.notice, self.lens_refusals) = (None, None);
        self.failures.clear();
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
                self.notice = Some(Err(t("Tutup aplikasinya terlebih dahulu.", "Quit the app first.").into()));
            }
            Act::Confirm(t) => self.confirm = Some(t),
            Act::Cancel => self.job.iter().for_each(|p| p.cancel()),
            Act::Apps => self.load_apps(),
            Act::LeavePlan => self.plan = None,
            Act::Disk => self.scan_disk(self.env.root.clone(), None),
            Act::History => (self.view, self.settings_tab, self.notice) = (View::Settings, settings::Tab::History, None),
            Act::ClearPicks => self.lens_picked.clear(),
            Act::Updates => self.start(|env, p, tx| {
                let r = apps::updates(&apps::list(env, p), p);
                // A cancelled check says nothing about the apps it did not get to.
                if !p.cancelled() {
                    let _ = tx.send(r.map_or_else(|e| Msg::Notice(Err(e)), Msg::Updates));
                    if homebrew::installed(env).is_some() {
                        p.set_stage(t("Bertanya ke Homebrew", "Asking Homebrew"));
                        let _ = tx.send(Msg::Brew(homebrew::outdated(env)));
                    }
                }
            }),
            Act::Home => self.scan_disk(self.env.home.clone(), None),
            Act::Cloud => self.start(|env, p, tx| {
                let v = cloud::scan(env, p);
                if !p.cancelled() {
                    let files = offload::scan(env, p);
                    if !p.cancelled() {
                        let _ = tx.send(Msg::Cloud(v, files));
                    }
                }
            }),
            Act::Measure => {
                let full = self.access != Access::Missing;
                self.start(move |env, p, tx| { let _ = tx.send(Msg::Measured(sapu_core::trend::measure(env, full, p), true)); });
            }
            Act::Permissions => self.start(|env, _, tx| { let _ = tx.send(Msg::Permissions(protection::permissions(env))); }),
        }
    }

    /// `goal` is the folder to open afterwards. One left over from a cancelled scan must not count.
    fn scan_disk(&mut self, root: PathBuf, goal: Option<PathBuf>) {
        self.lens_goal = goal;
        self.start(move |_, p, tx| {
            let n = lens::scan(&root, p);
            if !p.cancelled() {
                let _ = tx.send(Msg::Lens(n));
            }
        });
    }
}

impl Sapu {
    /// Everything in the main window.
    fn page(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let view = self.view;
        look::background(&ctx, ui.painter(), ui.max_rect(), &view.skin());
        egui::Panel::left("nav").exact_size(228.0).resizable(false).show_separator_line(false)
            .frame(Frame::new().fill(Color32::from_black_alpha(74)).inner_margin(12)).show(ui, |ui| self.sidebar(ui));

        // These pages stay readable during a job; the others show its progress.
        let job = self.job.clone().filter(|_| !matches!(view, View::Status | View::About));
        let page = egui::Id::unique((view as u8, self.cleanup, self.clutter, self.protection as u8, self.apps_tab as u8, (self.about_tab as u8, self.settings_tab as u8, self.lens_tab as u8), job.is_some(), self.found.len(), self.plan.is_some(), &self.lens_path)).value();
        self.motion.frame(&ctx, view, page, job.is_some());
        let spin = job.is_some().then(|| Stage::get(&ctx).clock);
        egui::Panel::top("alat").exact_size(52.0).resizable(false).show_separator_line(false)
            .frame(Frame::new().fill(Color32::from_black_alpha(36)).inner_margin(Margin::symmetric(18, 0))).show(ui, |ui| self.toolbar(ui, job.is_some()));
        self.tools.clear();
        egui::CentralPanel::default().frame(Frame::new().inner_margin(Margin { left: 18, right: 18, top: 0, bottom: 14 })).show(ui, |ui| {
            let full = ui.max_rect();
            let dock = if job.is_some() || !matches!(view, View::Status | View::Performance | View::Settings | View::About) { 116.0 } else { 0.0 };
            let mut page = ui.new_child(egui::UiBuilder::new().max_rect(full.with_max_y(full.bottom() - dock)));
            page.set_opacity(0.25 + 0.75 * Stage::get(&ctx).enter(0.0));
            self.cta = None;
            if let Some(p) = &job {
                let object = self.object();
                hero(&mut page, view, object, &p.stage(), &if p.files() == 0 { t("Harap tunggu", "Please wait").into() } else { tf!("{} berkas diperiksa", "{} files checked", p.files()) }, spin);
                self.offer(if p.cancelled() { t("Berhenti…", "Stopping…") } else { t("Batal", "Cancel") }, String::new(), Act::Cancel, !p.cancelled());
            } else {
                page.add_space(14.0);
                self.notice_bar(&mut page);
                egui::ScrollArea::vertical().id_salt((view as u8, match view { View::About => self.about_tab as u8, View::Settings => self.settings_tab as u8, View::Lens => self.lens_tab as u8, _ => 0 })).auto_shrink(false).show(&mut page, |ui| {
                    // Room for card shadows, which the scroll area would cut off.
                    Frame::new().inner_margin(Margin { left: 6, right: 12, top: 2, bottom: 16 }).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        match view {
                            View::Care => self.care(ui),
                            View::Cleanup => self.module(ui, self.cleanup),
                            View::Protection => self.protection(ui),
                            View::Performance => self.performance(ui),
                            View::Apps => self.apps(ui),
                            View::Clutter => self.module(ui, self.clutter),
                            View::Lens if self.lens_tab == LensTab::Trend => self.trend_page(ui),
                            View::Lens => self.lens(ui),
                            View::Cloud => self.cloud(ui),
                            View::Status => self.status(ui),
                            View::Settings => self.settings_page(ui),
                            View::About => self.about(ui),
                        }
                    });
                });
            }
            if let Some(c) = self.cta.take() {
                let at = pos2(full.center().x, full.bottom() - 48.0);
                if look::round_button(ui, at, view, c.label, &c.sub, c.enabled, spin).clicked() {
                    self.act(c.act);
                }
            }
            self.motion.confetti(&ctx, pos2(full.center().x, full.bottom() - 60.0));
        });
        self.confirm(&ctx);
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.window_hidden = false;
        tray::in_dock(true);
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }

    fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
    }

    /// A click on the menu bar icon opens the panel, and another one closes it.
    fn toggle_menu(&mut self, ctx: &egui::Context, icon: Rect, screen: Rect) {
        let mut m = self.menu.lock().unwrap();
        // Clicking the icon may already have closed the panel by taking the keyboard away from it.
        if m.place.is_some() {
            m.close();
            return;
        }
        if m.closed.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return;
        }
        m.open(menu::Place::new(icon, screen));
        // It may have been changed in System Settings.
        m.login = login::state(&self.env);
        drop(m);
        menu::collect(&self.menu, ctx);
        self.hidden.store(false, Relaxed);
        self.sampler.unpark();
    }

    /// Carries out what was clicked in the panel.
    fn menu_acts(&mut self, ctx: &egui::Context) {
        use menu::Go;
        let (acts, place) = { let mut m = self.menu.lock().unwrap(); (std::mem::take(&mut m.acts), m.place) };
        for go in acts {
            // Whatever needs the main window or a system dialog takes the panel's place.
            if !matches!(go, Go::Speed | Go::Eject(_) | Go::QuitApp(_) | Go::English(_) | Go::Muted(_) | Go::Percent(_) | Go::Login(_)) {
                self.menu.lock().unwrap().close();
            }
            match go {
                Go::Close => {}
                Go::Show(view) => {
                    self.view = view;
                    self.show_window(ctx);
                }
                Go::Care => {
                    self.view = View::Care;
                    self.show_window(ctx);
                    if self.job.is_none() {
                        self.act(Act::Care);
                    }
                }
                Go::Scan(m) => {
                    match m {
                        Module::Threats => (self.view, self.protection) = (View::Protection, ProtectionTab::Threats),
                        Module::Duplicates => (self.view, self.clutter) = (View::Clutter, m),
                        _ => (self.view, self.cleanup) = (View::Cleanup, m),
                    }
                    self.show_window(ctx);
                    if self.job.is_none() {
                        self.act(Act::Scan(vec![m]));
                    }
                }
                Go::Access => {
                    let _ = access::open_settings(&self.env);
                }
                Go::FreeRam => {
                    let (menu, env, ctx) = (self.menu.clone(), self.env.clone(), ctx.clone());
                    {
                        let mut m = menu.lock().unwrap();
                        if m.freeing.is_some() {
                            continue;
                        }
                        (m.freeing, m.freed) = (Some(Freeing::Password), None);
                    }
                    std::thread::spawn(move || {
                        let repaint = || [egui::ViewportId::ROOT, menu::main_id(), menu::side_id()].map(|id| ctx.request_repaint_of(id));
                        // The password dialog took the panel's place; it comes back to show how it goes.
                        let back = |m: &mut menu::Menu| {
                            let Some(place) = place.filter(|_| m.place.is_none()) else { return false };
                            m.open(place);
                            m.tab = Some(menu::Tab::Memory);
                            true
                        };
                        let r = performance::free_ram(&env, |now| {
                            let mut m = menu.lock().unwrap();
                            let begins = m.freeing == Some(Freeing::Password) && now != Freeing::Password;
                            m.freeing = Some(now);
                            let opened = begins && back(&mut m);
                            drop(m);
                            if opened {
                                menu::collect(&menu, &ctx);
                            }
                            repaint();
                        });
                        let mut m = menu.lock().unwrap();
                        // It was over before it could be seen running.
                        let opened = r.is_ok() && m.freeing == Some(Freeing::Password) && back(&mut m);
                        let seen = m.place.is_some();
                        (m.freeing, m.freed) = (None, Some(r.clone()));
                        drop(m);
                        if opened {
                            menu::collect(&menu, &ctx);
                        }
                        repaint();
                        if !seen {
                            monitor::notify(&match r {
                                Err(e) => tf!("RAM tidak dibebaskan: {e}", "RAM was not freed: {e}"),
                                Ok(n) => performance::freed_text(n),
                            });
                        }
                    });
                }
                Go::Speed => {
                    let (menu, env, ctx) = (self.menu.clone(), self.env.clone(), ctx.clone());
                    if std::mem::replace(&mut menu.lock().unwrap().testing, true) {
                        continue;
                    }
                    std::thread::spawn(move || {
                        let r = vitals::speed(&env);
                        let mut m = menu.lock().unwrap();
                        (m.testing, m.speed) = (false, Some(r));
                        drop(m);
                        ctx.request_repaint_of(menu::main_id());
                        ctx.request_repaint_of(menu::side_id());
                    });
                }
                Go::Eject(drive) => {
                    let (menu, env, ctx) = (self.menu.clone(), self.env.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let r = vitals::eject(&env, &drive);
                        let mut m = menu.lock().unwrap();
                        if r.is_ok() {
                            m.forget(&drive);
                        }
                        m.note = Some(r.map(|_| String::new()));
                        drop(m);
                        ctx.request_repaint_of(menu::main_id());
                        ctx.request_repaint_of(menu::side_id());
                    });
                }
                Go::QuitApp(pid) => {
                    tray::quit_app(pid);
                    self.sampler.unpark();
                }
                Go::English(on) => {
                    // Results of a running job would come in the old language.
                    if self.job.is_none() {
                        self.set_english(on);
                    }
                    ctx.request_repaint_of(menu::main_id());
                    ctx.request_repaint_of(menu::side_id());
                }
                Go::Muted(on) => self.set_muted(on),
                Go::Percent(on) => {
                    self.menu.lock().unwrap().set_percent(on);
                    if let (Some(t), Some(s)) = (&self.tray, &self.stat) {
                        t.update(s, on);
                    }
                }
                Go::Login(on) => {
                    let r = login::set(&self.env, on);
                    let now = login::state(&self.env);
                    self.menu.lock().unwrap().login = now;
                    if on && now == login::State::Blocked {
                        login::open_settings();
                    } else if let Err(e) = r {
                        std::thread::spawn(move || monitor::notify(&tf!("Buka saat login tidak bisa diubah: {e}", "Open at login could not be changed: {e}")));
                    }
                    ctx.request_repaint_of(menu::side_id());
                }
                Go::CleanScreen => self.menu.lock().unwrap().clean_screen(),
                Go::Quit => self.quit(ctx),
            }
        }
    }
}

impl eframe::App for Sapu {
    /// The panels round their corners off, so what is behind them has to show.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Also runs while the window is hidden, which keeps the menu bar item alive.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receive();
        for a in self.tray.iter().flat_map(|t| t.actions()).collect::<Vec<_>>() {
            match a {
                tray::Action::Panel { icon, screen } => self.toggle_menu(ctx, icon, screen),
                tray::Action::Open => self.show_window(ctx),
                tray::Action::Quit => self.quit(ctx),
            }
        }
        self.menu_acts(ctx);
        let panel = self.menu.lock().unwrap().active();
        self.hidden.store(self.window_hidden && !panel, Relaxed);
        if panel || self.tour.is_some() {
            // Windows are only created by a full pass, which a hidden main window would skip.
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::RequestPaintWhileHidden);
        }
        // With a menu bar item, closing the window only hides it.
        if self.tray.is_some() && !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
            self.window_hidden = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // A hidden window still gets a pass, at the start and to keep the panel alive. Drawing the page for
        // nobody would only hold up the menu bar icon.
        if !self.window_hidden {
            self.page(ui);
        }
        menu::windows(&self.menu, &ctx);
        if let Some(tab) = self.preview {
            self.menu.lock().unwrap().preview(ui, tab);
        }
        if let Some(mut tour) = self.tour.take() {
            tour.step(self);
            self.tour = Some(tour);
        }
    }
}
