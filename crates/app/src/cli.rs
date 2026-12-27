use crate::login;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use sapu_core::lang::t;
use sapu_core::*;
use std::path::PathBuf;

/// Sapu — pembersih dan perawat Mac. Tanpa perintah: membuka aplikasi.
#[derive(Parser)]
#[command(version)]
pub struct Args {
    /// Mulai di menu bar saja, tanpa jendela
    #[arg(long, hide = true)]
    pub at_login: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Memindai tanpa mengubah apa pun
    Scan {
        module: Module,
        #[arg(long)]
        json: bool,
    },
    /// Memindahkan item yang aman ke Tempat Sampah. Tanpa --yes hanya menampilkan rencana
    Clean {
        module: Module,
        #[arg(long)]
        yes: bool,
    },
    /// Daftar aplikasi terpasang
    Apps,
    /// Menghapus aplikasi beserta berkas terkaitnya. Tanpa --yes hanya menampilkan rencana
    Uninstall {
        name: String,
        #[arg(long)]
        yes: bool,
    },
    /// Memeriksa pembaruan (menghubungi server pembuat aplikasi)
    Updates,
    /// Memasang pembaruan satu aplikasi. Tanpa --yes hanya menampilkan rencana
    Update {
        name: String,
        #[arg(long)]
        yes: bool,
    },
    /// Isi folder diurutkan menurut ukuran
    Lens { path: Option<PathBuf> },
    /// Folder yang membesar menurut catatan. Dengan --measure mengukur sekarang tanpa menyimpannya
    Growth {
        #[arg(long)]
        measure: bool,
    },
    /// Berkas iCloud yang bisa dilepas dari Mac ini, atau melepas satu berkas
    Offload { file: Option<PathBuf> },
    /// Memeriksa versi baru Sapu. Dengan --yes langsung memasangnya
    SelfUpdate {
        #[arg(long)]
        yes: bool,
    },
    /// Kondisi sistem saat ini
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Daftar tugas perawatan, atau jalankan salah satunya
    Maintain { task: Option<String> },
    /// Apakah Sapu terbuka saat login, atau mengubahnya
    Login { change: Option<Switch> },
    /// Yang pernah dibuang, dan apakah masih bisa dikembalikan
    History,
    /// Mengembalikan pembersihan terakhir dari Tempat Sampah. Tanpa --yes hanya menampilkan rencana
    Restore {
        #[arg(long)]
        yes: bool,
    },
    /// Daftar yang tidak boleh disentuh Sapu, atau mengubahnya
    Exclude {
        #[arg(value_enum, requires = "path")]
        change: Option<Change>,
        path: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum Change {
    Add,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum Switch {
    On,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, ValueEnum)]
pub enum Module {
    Junk,
    Ai,
    Mail,
    System,
    Trash,
    Threats,
    Privacy,
    Leftovers,
    Large,
    Duplicates,
    Similar,
    Downloads,
    Projects,
}

impl Module {
    pub fn scan(self, env: &Env, p: &Progress) -> Vec<Group> {
        let mut found = match self {
            Module::Junk => junk::scan(env, p),
            Module::Ai => junk::ai(env, p),
            Module::Mail => junk::mail(env, p),
            Module::System => junk::system(env, p),
            Module::Trash => junk::trash_bin(env, p),
            Module::Threats => protection::scan(env, p),
            Module::Privacy => privacy::scan(env, p),
            Module::Leftovers => apps::leftovers(env, p),
            Module::Large => clutter::large_and_old(env, p),
            Module::Duplicates => clutter::duplicates(env, p),
            Module::Similar => clutter::similar_images(env, p),
            Module::Downloads => clutter::downloads(env, p),
            Module::Projects => projects::scan(env, p),
        };
        // Being an exception is no reason to hide that something looks like malware.
        if self != Module::Threats {
            env.rules.filter(env, &mut found);
        }
        found
    }
}

/// Parses the command line with its help in the chosen language.
pub fn parse() -> Args {
    let mut c = Args::command();
    if lang::english() {
        c = c.about("Sapu, a cleaner and caretaker for your Mac. Without a command: opens the app.");
        for (name, about) in [
            ("scan", "Scan without changing anything"),
            ("clean", "Move safe items to the Trash. Without --yes only shows the plan"),
            ("apps", "List installed apps"),
            ("uninstall", "Remove an app with its related files. Without --yes only shows the plan"),
            ("updates", "Check for updates (contacts the developers' servers)"),
            ("update", "Install the update of one app. Without --yes only shows the plan"),
            ("lens", "Contents of a folder by size"),
            ("growth", "Folders that grew, going by the records. With --measure measures now without saving"),
            ("offload", "iCloud files that can be taken off this Mac, or take off one file"),
            ("self-update", "Look for a new Sapu. With --yes installs it"),
            ("status", "Current state of the system"),
            ("maintain", "List maintenance tasks, or run one"),
            ("history", "What was removed, and whether it can still be put back"),
            ("restore", "Put back the last clean from the Trash. Without --yes only shows the plan"),
            ("exclude", "List what Sapu must never touch, or change it"),
            ("login", "Whether Sapu opens at login, or change it"),
        ] {
            c = c.mut_subcommand(name, |s| s.about(about));
        }
    }
    Args::from_arg_matches(&c.get_matches()).unwrap_or_else(|e| e.exit())
}

fn json(v: &impl serde::Serialize) -> Result<(), String> {
    println!("{}", serde_json::to_string_pretty(v).map_err(|e| e.to_string())?);
    Ok(())
}

fn print(env: &Env, groups: &[Group]) {
    for g in groups {
        println!("\n{} — {}\n  {}", g.title, human(g.total()), g.detail);
        for i in g.items.iter().take(25) {
            let note = if i.note.is_empty() { String::new() } else { format!("  ({})", i.note) };
            println!("  [{}] {:>9}  {}{note}", if i.selected { 'x' } else { ' ' }, human(i.size), env.pretty(&i.path));
        }
        if g.items.len() > 25 {
            println!("{}", tf!("  … dan {} lagi", "  … and {} more", g.items.len() - 25));
        }
    }
    let (all, sel) = (groups.iter().map(Group::total).sum(), groups.iter().map(Group::selected).sum());
    println!("\n{}", tf!("Ditemukan {}, ditandai aman [x] {}", "Found {}, marked safe [x] {}", human(all), human(sel)));
}

fn execute(env: &Env, groups: &[Group], yes: bool, p: &Progress) -> Result<(), String> {
    print(env, groups);
    if groups.iter().all(|g| g.selected() == 0) {
        println!("{}", t("Tidak ada item yang ditandai aman. Tinjau sisanya lewat aplikasi.", "No items are marked safe. Review the rest in the app."));
        return Ok(());
    }
    if !yes {
        println!("{}", t("Belum ada yang diubah. Tambahkan --yes untuk memindahkan item [x] ke Tempat Sampah.", "Nothing was changed. Add --yes to move the [x] items to the Trash."));
        return Ok(());
    }
    let r = clean::clean(env, groups, p);
    println!("{}", tf!("{} item ({}) dipindahkan ke Tempat Sampah.", "{} items ({}) moved to the Trash.", r.removed, human(r.bytes)));
    for (path, why) in &r.failed {
        eprintln!("  {} {}: {why}", t("dilewati", "skipped"), env.pretty(path));
    }
    if r.failed.is_empty() { Ok(()) } else { Err(tf!("{} item dilewati", "{} items skipped", r.failed.len())) }
}

pub fn run(env: Env, c: Command) -> Result<(), String> {
    let p = Progress::default();
    match c {
        Command::Scan { module, json: j } => {
            let g = module.scan(&env, &p);
            if j { json(&g)? } else { print(&env, &g) }
        }
        Command::Clean { module, yes } => execute(&env, &module.scan(&env, &p), yes, &p)?,
        Command::Apps => {
            for a in apps::list(&env, &p) {
                println!("{:>9}  {} {}  {}", human(a.size), a.name, a.version, a.id);
            }
        }
        Command::Uninstall { name, yes } => {
            let list = apps::list(&env, &p);
            let hits: Vec<_> = list.iter().filter(|a| a.name.eq_ignore_ascii_case(&name) || a.id.eq_ignore_ascii_case(&name)).collect();
            match hits[..] {
                [app] => {
                    if yes && env.is_real() && monitor::is_app_running(app) {
                        return Err(tf!("tutup {} terlebih dahulu", "quit {} first", app.name));
                    }
                    execute(&env, &apps::uninstall_plan(&env, app, &p), yes, &p)?
                }
                [] => return Err(tf!("aplikasi \"{name}\" tidak ditemukan", "app \"{name}\" not found")),
                _ => return Err(t("lebih dari satu aplikasi cocok; gunakan bundle ID", "more than one app matches; use the bundle ID").into()),
            }
        }
        Command::Updates => {
            let u = apps::updates(&apps::list(&env, &p), &p)?;
            for x in &u {
                println!("{}  {} → {}", x.app.name, x.app.version, x.latest);
            }
            let brew = homebrew::outdated(&env)?;
            for x in &brew {
                println!("{}  {} → {}  (brew upgrade)", x.name, x.current, x.latest);
            }
            println!("{}", tf!("{} pembaruan ditemukan.", "{} updates found.", u.len() + brew.len()));
        }
        Command::Update { name, yes } => {
            let mut list = apps::list(&env, &p);
            list.retain(|a| a.name.eq_ignore_ascii_case(&name) || a.id.eq_ignore_ascii_case(&name));
            if list.len() != 1 {
                return Err(tf!("{} aplikasi cocok dengan \"{name}\"; gunakan nama lengkap atau bundle ID", "{} apps match \"{name}\"; use the full name or bundle ID", list.len()));
            }
            let Some(u) = apps::updates(&list, &p)?.pop() else {
                println!("{}", t("Tidak ada pembaruan yang ditemukan.", "No update was found."));
                return Ok(());
            };
            println!("{}  {} → {}\n{}", u.app.name, u.app.version, u.latest, u.url);
            if yes {
                println!("{}", install::install(&env, &u, &p)?);
            } else {
                println!("{}", t("Belum ada yang diubah. Tambahkan --yes untuk memasang.", "Nothing was changed. Add --yes to install."));
            }
        }
        Command::Lens { path } => {
            let root = path.unwrap_or(env.home.clone());
            let tree = lens::scan(&root, &p).ok_or(t("folder tidak dapat dibaca", "the folder cannot be read"))?;
            println!("{:>9}  {}", human(tree.size), env.pretty(&tree.path));
            for c in tree.children.iter().take(30) {
                println!("{:>9}  {}{}", human(c.size), c.name, if c.is_dir { "/" } else { "" });
            }
        }
        Command::Growth { measure } => {
            let mut trend = trend::Trend::load(&env);
            if measure {
                let full = access::full_disk(&env) != access::Access::Missing;
                let sizes = trend::measure(&env, full, &p).ok_or(t("dibatalkan", "cancelled"))?;
                let mut top: Vec<_> = sizes.folders.iter().collect();
                top.sort_by_key(|f| std::cmp::Reverse(f.1));
                for (path, size) in top.into_iter().take(15) {
                    println!("{:>9}  {}", human(*size), env.pretty(path.as_ref()));
                }
                trend.add_sizes(sizes);
            }
            match trend.compare(7) {
                None => println!("{}", t("Belum ada pengukuran dari hari lain untuk dibandingkan.", "There is no measurement from another day to compare with.")),
                Some((old, new)) => for g in trend::growth(old, new) {
                    println!("+{:>9}  {}", human(g.grew), env.pretty(g.path.as_ref()));
                },
            }
        }
        Command::Offload { file: None } => print(&env, &offload::scan(&env, &p)),
        Command::Offload { file: Some(f) } => {
            offload::evict(&env, &std::path::absolute(f).map_err(|e| e.to_string())?)?;
            println!("{}", t("Dilepas dari Mac ini. Berkasnya tetap ada di iCloud.", "Taken off this Mac. The file is still in iCloud."));
        }
        Command::SelfUpdate { yes } => {
            let (latest, own) = (release::latest()?, env!("CARGO_PKG_VERSION"));
            if !apps::newer(&latest, own) {
                println!("{}", tf!("Sapu {own} sudah versi terbaru.", "Sapu {own} is up to date."));
            } else if yes {
                let app = release::upgrade(&env, &latest, &p)?;
                println!("{}", tf!("Sapu {latest} terpasang di {}.", "Sapu {latest} is installed at {}.", app.display()));
            } else {
                println!("{}", tf!("Sapu {own} → {latest}. Tambahkan --yes untuk memasang.", "Sapu {own} → {latest}. Add --yes to install."));
            }
        }
        Command::History => {
            for b in history::load(&env).iter().rev() {
                for e in &b.entries {
                    let state = match e.state {
                        history::State::InTrash => t("di Tempat Sampah", "in the Trash"),
                        history::State::Restored => t("sudah kembali", "put back"),
                        history::State::Gone => t("sudah dihapus", "deleted"),
                    };
                    println!("{}  {:>9}  {:<16}  {}", e.when, human(e.size), state, env.pretty(&e.path));
                }
            }
        }
        Command::Restore { yes } => {
            let all = history::load(&env);
            let last: Vec<_> = all.iter().map(|b| b.entries.iter().filter(|e| e.state == history::State::InTrash).collect::<Vec<_>>()).find(|v| !v.is_empty()).unwrap_or_default();
            let mut failed = 0;
            for e in &last {
                match if yes { history::restore(&env, e) } else { Ok(()) } {
                    Ok(()) => println!("{:>9}  {}", human(e.size), env.pretty(&e.path)),
                    Err(why) => {
                        failed += 1;
                        eprintln!("  {} {}: {why}", t("dilewati", "skipped"), env.pretty(&e.path));
                    }
                }
            }
            if last.is_empty() {
                println!("{}", t("Tidak ada yang bisa dikembalikan.", "There is nothing to put back."));
            } else if !yes {
                println!("{}", t("Belum ada yang diubah. Tambahkan --yes untuk mengembalikan.", "Nothing was changed. Add --yes to put these back."));
            }
            if failed > 0 {
                return Err(tf!("{failed} item dilewati", "{failed} items skipped"));
            }
        }
        Command::Exclude { change, path } => {
            let env = match change.zip(path) {
                Some((c, path)) => rules::change(&env, &std::path::absolute(path).map_err(|e| e.to_string())?, c == Change::Add)?,
                None => env,
            };
            for p in &env.rules.list {
                println!("{}", env.pretty(p));
            }
        }
        Command::Login { change } => {
            if let Some(c) = change {
                login::set(&env, c == Switch::On)?;
            }
            println!("{}", match login::state(&env) {
                login::State::On => "on",
                login::State::Off => "off",
                login::State::Blocked => t("diblokir di System Settings › Login Items", "blocked in System Settings › Login Items"),
            });
        }
        Command::Status { json: j } => {
            let mut m = monitor::Monitor::new()?;
            std::thread::sleep(std::time::Duration::from_millis(500));
            let s = m.sample();
            if j {
                return json(&s);
            }
            println!("{}\nCPU   {}", s.os, tf!("{:.0}% dari {} core", "{:.0}% of {} cores", s.cpu, s.cores));
            println!("RAM   {}", tf!("{} dari {}", "{} of {}", human(s.mem_used), human(s.mem_total)));
            println!("Disk  {}", tf!("{} tersisa dari {}", "{} free of {}", human(s.disk_free), human(s.disk_total)));
            for (_, w) in monitor::health(&s) {
                println!("! {w}");
            }
        }
        Command::Maintain { task: None } => {
            for x in performance::TASKS {
                println!("{:<12} {}{}\n             {}", x.id, x.title(), if x.admin { " (admin)" } else { "" }, x.detail());
            }
        }
        Command::Maintain { task: Some(id) } => {
            let x = performance::TASKS.iter().find(|x| x.id == id).ok_or(t("tugas tidak dikenal", "unknown task"))?;
            println!("{}\n{}", x.title(), performance::run_task(&env, x, &p)?);
        }
    }
    Ok(())
}
