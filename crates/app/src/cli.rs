use clap::{Parser, Subcommand, ValueEnum};
use sapu_core::*;
use std::path::PathBuf;

/// Sapu — pembersih dan perawat Mac. Tanpa perintah: membuka aplikasi.
#[derive(Parser)]
#[command(version)]
pub struct Args {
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
    /// Kondisi sistem saat ini
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Daftar tugas perawatan, atau jalankan salah satunya
    Maintain { task: Option<String> },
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
}

impl Module {
    pub fn scan(self, env: &Env, p: &Progress) -> Vec<Group> {
        match self {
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
        }
    }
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
            println!("  … dan {} lagi", g.items.len() - 25);
        }
    }
    let (all, sel) = (groups.iter().map(Group::total).sum(), groups.iter().map(Group::selected).sum());
    println!("\nDitemukan {}, ditandai aman [x] {}", human(all), human(sel));
}

fn execute(env: &Env, groups: &[Group], yes: bool, p: &Progress) -> Result<(), String> {
    print(env, groups);
    if groups.iter().all(|g| g.selected() == 0) {
        println!("Tidak ada item yang ditandai aman. Tinjau sisanya lewat aplikasi.");
        return Ok(());
    }
    if !yes {
        println!("Belum ada yang diubah. Tambahkan --yes untuk memindahkan item [x] ke Tempat Sampah.");
        return Ok(());
    }
    let r = clean::clean(env, groups, p);
    println!("{} item ({}) dipindahkan ke Tempat Sampah.", r.removed, human(r.bytes));
    for (path, why) in &r.failed {
        eprintln!("  dilewati {}: {why}", env.pretty(path));
    }
    if r.failed.is_empty() { Ok(()) } else { Err(format!("{} item dilewati", r.failed.len())) }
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
                    if yes && env.is_real() && monitor::is_running(&app.name) {
                        return Err(format!("tutup {} terlebih dahulu", app.name));
                    }
                    execute(&env, &apps::uninstall_plan(&env, app, &p), yes, &p)?
                }
                [] => return Err(format!("aplikasi \"{name}\" tidak ditemukan")),
                _ => return Err("lebih dari satu aplikasi cocok; gunakan bundle ID".into()),
            }
        }
        Command::Updates => {
            let u = apps::updates(&apps::list(&env, &p), &p);
            for x in &u {
                println!("{}  {} → {}", x.app.name, x.app.version, x.latest);
            }
            println!("{} pembaruan ditemukan.", u.len());
        }
        Command::Update { name, yes } => {
            let mut list = apps::list(&env, &p);
            list.retain(|a| a.name.eq_ignore_ascii_case(&name) || a.id.eq_ignore_ascii_case(&name));
            if list.len() != 1 {
                return Err(format!("{} aplikasi cocok dengan \"{name}\"; gunakan nama lengkap atau bundle ID", list.len()));
            }
            let Some(u) = apps::updates(&list, &p).pop() else {
                println!("Tidak ada pembaruan yang ditemukan.");
                return Ok(());
            };
            println!("{}  {} → {}\n{}", u.app.name, u.app.version, u.latest, u.url);
            if yes {
                println!("{}", install::install(&env, &u, &p)?);
            } else {
                println!("Belum ada yang diubah. Tambahkan --yes untuk memasang.");
            }
        }
        Command::Lens { path } => {
            let root = path.unwrap_or(env.home.clone());
            let t = lens::scan(&root, &p).ok_or("folder tidak dapat dibaca")?;
            println!("{:>9}  {}", human(t.size), env.pretty(&t.path));
            for c in t.children.iter().take(30) {
                println!("{:>9}  {}{}", human(c.size), c.name, if c.is_dir { "/" } else { "" });
            }
        }
        Command::Status { json: j } => {
            let mut m = monitor::Monitor::new()?;
            std::thread::sleep(std::time::Duration::from_millis(500));
            let s = m.sample();
            if j {
                return json(&s);
            }
            println!("{}\nCPU   {:.0}% dari {} core", s.os, s.cpu, s.cores);
            println!("RAM   {} dari {}", human(s.mem_used), human(s.mem_total));
            println!("Disk  {} tersisa dari {}", human(s.disk_free), human(s.disk_total));
            for (_, w) in monitor::health(&s) {
                println!("! {w}");
            }
        }
        Command::Maintain { task: None } => {
            for t in performance::TASKS {
                println!("{:<12} {}{}\n             {}", t.id, t.title, if t.admin { " (admin)" } else { "" }, t.detail);
            }
        }
        Command::Maintain { task: Some(id) } => {
            let t = performance::TASKS.iter().find(|t| t.id == id).ok_or("tugas tidak dikenal")?;
            println!("{}\n{}", t.title, performance::run_task(&env, t)?);
        }
    }
    Ok(())
}
