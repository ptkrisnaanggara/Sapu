use crate::lang::t;
use crate::tf;
use serde::Serialize;
use std::collections::HashMap;
use std::process::Command;
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, ProcessesToUpdate, System};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    pub cpu: f32,
    pub cores: usize,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub disk_free: u64,
    pub disk_total: u64,
    pub rx_per_s: u64,
    pub tx_per_s: u64,
    pub battery: Option<Battery>,
    /// Name, CPU percent, memory.
    pub top: Vec<(String, f32, u64)>,
    pub uptime: u64,
    pub os: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

pub struct Monitor {
    sys: System,
    net: Networks,
    last: Instant,
    battery: Option<(Instant, Option<Battery>)>,
}

impl Monitor {
    pub fn new() -> Result<Monitor, String> {
        let mut sys = System::new().map_err(|e| e.to_string())?;
        sys.refresh_cpu_usage();
        let net = Networks::new_with_refreshed_list().map_err(|e| e.to_string())?;
        Ok(Monitor { sys, net, last: Instant::now(), battery: None })
    }

    /// CPU and network rates cover the time since the previous call.
    pub fn sample(&mut self) -> Snapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);
        self.net.refresh(true);
        let secs = self.last.elapsed().as_secs_f64().max(0.1);
        self.last = Instant::now();

        let (disk_free, disk_total) = Disks::new_with_refreshed_list().ok()
            .and_then(|l| l.iter().find(|d| d.mount_point() == std::path::Path::new("/"))
                .map(|d| (d.available_space(), d.total_space())))
            .unwrap_or_default();
        let mut top: Vec<_> = self.sys.processes().values()
            .filter(|p| p.thread_kind().is_none())
            .map(|p| (p.name().to_string_lossy().into_owned(), p.cpu_usage(), p.memory())).collect();
        top.sort_by_key(|t| std::cmp::Reverse(t.2));
        top.truncate(6);
        // Loopback traffic never leaves the machine.
        let rate = |f: fn(&sysinfo::NetworkData) -> u64| -> u64 {
            let sum: u64 = self.net.iter().filter(|(n, _)| !n.to_string_lossy().starts_with("lo")).map(|(_, d)| f(d)).sum();
            (sum as f64 / secs) as u64
        };
        Snapshot {
            cpu: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().len(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            disk_free,
            disk_total,
            rx_per_s: rate(|d| d.received()),
            tx_per_s: rate(|d| d.transmitted()),
            battery: self.battery(),
            top,
            uptime: System::uptime().unwrap_or_default(),
            os: System::long_os_version().unwrap_or_default(),
        }
    }
}

impl Monitor {
    /// Changes slowly and needs a helper process, so it is read at most twice a minute.
    fn battery(&mut self) -> Option<Battery> {
        if self.battery.as_ref().is_none_or(|b| b.0.elapsed() > Duration::from_secs(30)) {
            self.battery = Some((Instant::now(), battery()));
        }
        self.battery.as_ref().and_then(|b| b.1.clone())
    }
}

fn battery() -> Option<Battery> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let out = Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().ok()?;
    parse_battery(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_battery(out: &str) -> Option<Battery> {
    let line = out.lines().find(|l| l.contains("InternalBattery"))?;
    let digits: Vec<char> = line.split('%').next()?.chars().rev().take_while(char::is_ascii_digit).collect();
    let percent = digits.into_iter().rev().collect::<String>().parse().ok()?;
    Some(Battery { percent, charging: out.contains("'AC Power'") })
}

/// Assumes the process is running when the process list is unavailable.
pub fn is_running(process: &str) -> bool {
    let Ok(mut s) = System::new() else { return true };
    s.refresh_processes(ProcessesToUpdate::All, true);
    s.processes().values().any(|p| p.name().eq_ignore_ascii_case(process))
}

/// Any process started from inside the bundle, helpers included.
pub fn is_app_running(app: &crate::apps::App) -> bool {
    let Ok(mut s) = System::new() else { return true };
    s.refresh_processes(ProcessesToUpdate::All, true);
    s.processes().values().any(|p| p.exe().is_some_and(|e| e.starts_with(&app.path)) || p.name().eq_ignore_ascii_case(&app.name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Problem {
    Disk,
    Memory,
    Uptime,
    Battery,
}

/// Problems worth telling the user about. Empty means healthy.
pub fn health(s: &Snapshot) -> Vec<(Problem, String)> {
    let mut v = vec![];
    if s.disk_total > 0 && s.disk_free * 10 < s.disk_total {
        v.push((Problem::Disk, tf!("Ruang disk tinggal {}", "Only {} of disk space left", crate::human(s.disk_free))));
    }
    if s.mem_total > 0 && s.mem_used * 10 > s.mem_total * 9 {
        v.push((Problem::Memory, t("Pemakaian RAM di atas 90%", "RAM use is above 90%").into()));
    }
    if s.uptime > 30 * 86_400 {
        v.push((Problem::Uptime, tf!("Belum dimulai ulang selama {} hari", "Not restarted for {} days", s.uptime / 86_400)));
    }
    if s.battery.as_ref().is_some_and(|b| b.percent < 15 && !b.charging) {
        v.push((Problem::Battery, t("Baterai hampir habis", "Battery almost empty").into()));
    }
    v
}

/// Decides when a problem deserves a notification: it must persist, and is not repeated for hours.
#[derive(Default)]
pub struct Alerts {
    streak: HashMap<Problem, u32>,
    told: HashMap<Problem, Instant>,
}

impl Alerts {
    const PERSIST: u32 = 3;
    const QUIET: Duration = Duration::from_secs(6 * 3600);

    pub fn update(&mut self, problems: &[(Problem, String)], now: Instant) -> Vec<String> {
        self.streak.retain(|k, _| problems.iter().any(|p| p.0 == *k));
        let mut out = vec![];
        for (kind, text) in problems {
            let n = self.streak.entry(*kind).or_default();
            *n += 1;
            let recent = self.told.get(kind).is_some_and(|t| now.duration_since(*t) < Self::QUIET);
            // Uptime is a hint for the status page, not something to interrupt for.
            if *n >= Self::PERSIST && !recent && *kind != Problem::Uptime {
                self.told.insert(*kind, now);
                out.push(text.clone());
            }
        }
        out
    }
}

/// Shows a macOS notification. The text is passed as an argument, never as script.
pub fn notify(text: &str) {
    if cfg!(target_os = "macos") {
        let _ = Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e", "display notification (item 1 of argv) with title \"Sapu\"", "-e", "end run", text])
            .output();
    }
}
