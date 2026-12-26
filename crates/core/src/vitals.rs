//! What the menu bar panel shows beyond [`crate::monitor`]. Everything here is read with macOS's own tools,
//! none of which asks the user for a permission, and it is only collected while the panel is open.

use crate::monitor::{Battery, Consumer, Snapshot};
use crate::performance::run;
use crate::{Env, Progress, fsutil, protection};
use plist::{Dictionary, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{Components, Disks};

#[derive(Clone, Debug, Default)]
pub struct Vitals {
    /// Such as "MacBook Pro".
    pub model: String,
    /// Such as "Apple M2 Pro".
    pub chip: String,
    /// Percent, as macOS judges it. Differs from the share in use, which includes caches.
    pub pressure: Option<u8>,
    pub memory: Option<Memory>,
    /// Of the processor, in °C.
    pub temperature: Option<f32>,
    pub power: Option<Power>,
    /// Name of the connection in use, such as "Wi-Fi". `None` while offline.
    pub link: Option<String>,
    pub devices: Vec<Device>,
    pub drives: Vec<Drive>,
    pub startup: protection::Startup,
    /// `None` when macOS does not let us look.
    pub trash: Option<u64>,
    pub cleaned: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    pub active: u64,
    pub wired: u64,
    pub compressed: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Power {
    pub battery: Battery,
    /// Until empty, or until full while charging.
    pub minutes: Option<u32>,
    pub cycles: Option<u32>,
    /// Capacity left compared with new, in percent.
    pub health: Option<u8>,
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub name: String,
    pub path: PathBuf,
    pub free: u64,
    pub total: u64,
}

/// Keeps what is slow to read or never changes.
#[derive(Default)]
pub struct Reader {
    names: Option<(String, String)>,
    slow: Option<(Instant, Vec<Device>, protection::Startup, Option<u64>)>,
}

impl Reader {
    pub fn read(&mut self, env: &Env) -> Vitals {
        if !env.is_real() {
            return pretend(env);
        }
        let get = |cmd: &str, args: &[&str]| if cfg!(target_os = "macos") { run(cmd, args).unwrap_or_default() } else { String::new() };
        let (model, chip) = self.names.get_or_insert_with(|| {
            let hardware = get("/usr/sbin/system_profiler", &["SPHardwareDataType", "-xml"]);
            (machine(&hardware).unwrap_or_else(|| "Mac".into()), get("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"]))
        }).clone();
        if self.slow.as_ref().is_none_or(|s| s.0.elapsed() > Duration::from_secs(30)) {
            let trash = env.home.join(".Trash");
            let trash = std::fs::read_dir(&trash).is_ok().then(|| fsutil::size_of(&trash, &Progress::default()));
            let devices = bluetooth(&get("/usr/sbin/system_profiler", &["SPBluetoothDataType", "-xml"]));
            self.slow = Some((Instant::now(), devices, protection::startup(env), trash));
        }
        let (_, devices, startup, trash) = self.slow.clone().unwrap();
        Vitals {
            model,
            chip,
            pressure: get("/usr/sbin/sysctl", &["-n", "kern.memorystatus_level"]).parse::<u8>().ok().map(|free| 100 - free.min(100)),
            memory: memory(&get("/usr/bin/vm_stat", &[])),
            temperature: temperature(),
            power: power(&get("/usr/bin/pmset", &["-g", "batt"]), &get("/usr/sbin/ioreg", &["-arn", "AppleSmartBattery"])),
            link: link(&get("/sbin/route", &["-n", "get", "default"]), &get("/usr/sbin/networksetup", &["-listallhardwareports"])),
            devices,
            drives: drives(),
            startup,
            trash,
            cleaned: env.lib("Logs/Sapu/history.log").metadata().and_then(|m| m.modified()).ok(),
        }
    }
}

fn dictionaries(xml: &str) -> Vec<Dictionary> {
    Value::from_reader_xml(xml.as_bytes()).ok().and_then(Value::into_array).into_iter().flatten().filter_map(Value::into_dictionary).collect()
}

/// The `_items` of a `system_profiler -xml` report.
fn items(xml: &str) -> Vec<Dictionary> {
    dictionaries(xml).into_iter().filter_map(|mut d| d.remove("_items")?.into_array()).flatten().filter_map(Value::into_dictionary).collect()
}

fn machine(xml: &str) -> Option<String> {
    items(xml).iter().find_map(|d| d.get("machine_name")?.as_string().map(str::to_owned))
}

/// Connected Bluetooth devices. macOS 11 lists every known device and marks the connected ones.
pub fn bluetooth(xml: &str) -> Vec<Device> {
    let mut out = vec![];
    for (key, old) in [("device_connected", false), ("device_title", true)] {
        for d in items(xml).iter().filter_map(|d| d.get(key)?.as_array()).flatten().filter_map(Value::as_dictionary) {
            for (name, about) in d.iter().filter_map(|(k, v)| Some((k, v.as_dictionary()?))) {
                let text = |k: &str| about.get(k).and_then(Value::as_string);
                if old && text("device_isconnected") != Some("attrib_Yes") {
                    continue;
                }
                let level = |k: &str| text(k)?.trim().trim_end_matches('%').parse::<u8>().ok();
                // Earbuds report each side; the emptier one is what matters.
                let battery = level("device_batteryLevelMain").or(level("device_batteryLevel")).or(level("device_batteryPercent"))
                    .or_else(|| [level("device_batteryLevelLeft"), level("device_batteryLevelRight")].into_iter().flatten().min());
                out.push(Device { name: name.clone(), battery });
            }
        }
    }
    out
}

pub fn memory(vm_stat: &str) -> Option<Memory> {
    let page: u64 = vm_stat.split("page size of ").nth(1)?.split(' ').next()?.parse().ok()?;
    let pages = |name: &str| -> Option<u64> {
        vm_stat.lines().find_map(|l| l.strip_prefix(name))?.trim_start_matches(':').trim().trim_end_matches('.').parse().ok()
    };
    Some(Memory {
        active: pages("Pages active")? * page,
        wired: pages("Pages wired down")? * page,
        compressed: pages("Pages occupied by compressor")? * page,
    })
}

/// Memory nothing uses at all, not even as a cache.
pub fn free_memory(vm_stat: &str) -> Option<u64> {
    let page: u64 = vm_stat.split("page size of ").nth(1)?.split(' ').next()?.parse().ok()?;
    let free: u64 = vm_stat.lines().find_map(|l| l.strip_prefix("Pages free:"))?.trim().trim_end_matches('.').parse().ok()?;
    Some(free * page)
}

pub fn power(pmset: &str, ioreg: &str) -> Option<Power> {
    let battery = crate::monitor::parse_battery(pmset)?;
    // "2:12 remaining"; macOS prints "(no estimate)" or "0:00" while it does not know.
    let minutes = pmset.split(" remaining").next().filter(|s| s.len() < pmset.len())
        .and_then(|s| s.rsplit(' ').next()?.split_once(':'))
        .and_then(|(h, m)| Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)).filter(|m| *m > 0);
    let facts = dictionaries(ioreg).into_iter().next().unwrap_or_default();
    let number = |k: &str| facts.get(k).and_then(Value::as_signed_integer).filter(|n| *n > 0);
    // Newer Macs give MaxCapacity in percent and the real figure under another name.
    let health = number("AppleRawMaxCapacity").or(number("MaxCapacity").filter(|n| *n > 100))
        .zip(number("DesignCapacity")).map(|(now, new)| (now * 100 / new).min(100) as u8);
    Some(Power {
        battery,
        minutes,
        cycles: number("CycleCount").map(|n| n as u32),
        health,
        temperature: number("Temperature").map(|n| n as f32 / 100.0),
    })
}

/// Name of the hardware behind the default route.
pub fn link(route: &str, ports: &str) -> Option<String> {
    let device = route.lines().find_map(|l| l.trim().strip_prefix("interface: "))?;
    if ["utun", "ppp", "ipsec"].iter().any(|v| device.starts_with(v)) {
        return Some("VPN".into());
    }
    let mut name = None;
    for l in ports.lines() {
        if let Some(n) = l.strip_prefix("Hardware Port: ") {
            name = Some(n);
        } else if l.strip_prefix("Device: ") == Some(device) {
            break;
        } else if l.is_empty() {
            name = None;
        }
    }
    Some(name.unwrap_or(device).to_owned())
}

fn temperature() -> Option<f32> {
    let all = Components::new_with_refreshed_list().ok()?;
    let cpu: Vec<f32> = all.iter()
        .filter(|c| ["tdie", "CPU", "SOC MTR", "ACC MTR"].iter().any(|n| c.label().contains(n)))
        .filter_map(|c| c.temperature()).filter(|t| (5.0..130.0).contains(t)).collect();
    (!cpu.is_empty()).then(|| cpu.iter().sum::<f32>() / cpu.len() as f32)
}

fn drives() -> Vec<Drive> {
    let Ok(all) = Disks::new_with_refreshed_list() else { return vec![] };
    all.iter().filter(|d| d.mount_point().starts_with("/Volumes")).map(|d| Drive {
        name: fsutil::name(d.mount_point()),
        path: d.mount_point().to_owned(),
        free: d.available_space(),
        total: d.total_space(),
    }).collect()
}

pub fn eject(env: &Env, drive: &Path) -> Result<(), String> {
    crate::performance::require_mac(env)?;
    run("/usr/sbin/diskutil", &["eject", &drive.to_string_lossy()]).map(|_| ())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    /// Bits per second.
    pub down: f64,
    pub up: f64,
}

/// Measures the connection with Apple's own tool, which exchanges data with Apple's servers.
pub fn speed(env: &Env) -> Result<Speed, String> {
    crate::performance::require_mac(env)?;
    let tool = "/usr/bin/networkQuality";
    if !Path::new(tool).exists() {
        return Err(crate::lang::t("Perlu macOS 12 atau lebih baru.", "Needs macOS 12 or later.").into());
    }
    parse_speed(&run(tool, &["-c"])?).ok_or_else(|| crate::lang::t("Hasilnya tidak terbaca.", "The result could not be read.").into())
}

pub fn parse_speed(json: &str) -> Option<Speed> {
    let number = |key: &str| json.split_once(&format!("\"{key}\""))?.1.trim_start_matches([' ', ':', '\n', '\t'])
        .split([',', '}', '\n']).next()?.trim().parse::<f64>().ok();
    Some(Speed { down: number("dl_throughput")?, up: number("ul_throughput")? })
}

/// Example values for a fake Mac, where nothing about the real computer should show.
fn pretend(env: &Env) -> Vitals {
    Vitals {
        model: "MacBook Pro".into(),
        chip: "Apple M2 Pro".into(),
        pressure: Some(34),
        memory: Some(Memory { active: 5_100_000_000, wired: 1_960_000_000, compressed: 2_330_000_000 }),
        temperature: Some(48.0),
        power: Some(Power { battery: Battery { percent: 79, charging: false }, minutes: Some(312), cycles: Some(61), health: Some(93), temperature: Some(29.4) }),
        link: Some("Wi-Fi".into()),
        devices: vec![Device { name: "AirPods Demo".into(), battery: Some(18) }, Device { name: "Magic Keyboard Demo".into(), battery: Some(74) }],
        drives: vec![Drive { name: "Cadangan".into(), path: "/Volumes/Cadangan".into(), free: 550_800_000_000, total: 1_000_000_000_000 }],
        startup: protection::startup(env),
        trash: Some(fsutil::size_of(&env.home.join(".Trash"), &Progress::default())),
        cleaned: None,
    }
}

/// The same for the figures of [`crate::monitor`].
pub fn pretend_snapshot(env: &Env, s: &mut Snapshot) {
    if env.is_real() {
        return;
    }
    (s.mem_used, s.mem_total, s.swap_used) = (9_390_000_000, 17_179_869_184, 0);
    (s.disk_free, s.disk_total) = (234_300_000_000, 494_380_000_000);
    (s.rx_per_s, s.tx_per_s, s.cores) = (513_000, 24_000, 12);
    s.uptime = 2 * 86_400 + 5 * 3_600;
    let app = |name: &str, cpu, mem| Consumer { name: name.into(), pid: 1, cpu, mem, app: Some(env.sys(&format!("/Applications/{name}.app"))) };
    s.by_memory = vec![app("Lukisan", 6.0, 2_920_000_000), app("Catatan", 1.2, 1_110_000_000), app("Lukisan Beta", 0.4, 675_000_000)];
    s.by_cpu = s.by_memory.clone();
}
