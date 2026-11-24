use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::cache::{Cached, Observed, Sample};
use crate::process::BoundedCommand;
use crate::util::MutexExt;

/// Shortest window a CPU delta is computed over. Both `/api/cpu` and the
/// dashboard batch call `sample()`; without this each would reset the other's
/// baseline, so the percentages jittered according to who asked last.
const CPU_MIN_INTERVAL: Duration = Duration::from_secs(2);

/// Previous CPU sample for delta calculation.
pub struct CpuTracker {
    prev: Mutex<Vec<CpuSample>>,
    recent: Cached<CpuUsage>,
}

struct CpuSample {
    user: u64,
    nice: u64,
    system: u64,
    idle: u64,
    iowait: u64,
    irq: u64,
    softirq: u64,
}

impl CpuSample {
    fn total(&self) -> u64 {
        self.user + self.nice + self.system + self.idle + self.iowait + self.irq + self.softirq
    }

    fn busy(&self) -> u64 {
        self.total() - self.idle - self.iowait
    }
}

#[derive(Serialize, Clone)]
pub struct CpuUsage {
    pub cores: Vec<f64>,
    pub overall: f64,
}

impl CpuTracker {
    pub fn new() -> Self {
        Self {
            prev: Mutex::new(Vec::new()),
            recent: Cached::default(),
        }
    }

    pub fn sample(&self) -> CpuUsage {
        self.recent
            .get_or_refresh(CPU_MIN_INTERVAL, || self.sample_fresh())
    }

    /// Take a baseline reading without publishing it, so the first real
    /// `sample()` measures a meaningful window rather than a few milliseconds.
    pub fn seed(&self) {
        let _ = self.sample_fresh();
    }

    fn sample_fresh(&self) -> CpuUsage {
        let current = read_cpu_samples();
        let mut prev = self.prev.safe_lock();

        let mut cores = Vec::new();
        let mut total_busy: u64 = 0;
        let mut total_all: u64 = 0;

        for (i, cur) in current.iter().enumerate() {
            if let Some(old) = prev.get(i) {
                let dt = cur.total().saturating_sub(old.total());
                let db = cur.busy().saturating_sub(old.busy());
                if dt > 0 {
                    let pct = (db as f64 / dt as f64) * 100.0;
                    cores.push((pct * 10.0).round() / 10.0);
                    total_busy += db;
                    total_all += dt;
                } else {
                    cores.push(0.0);
                }
            } else {
                cores.push(0.0);
            }
        }

        let overall = if total_all > 0 {
            let pct = (total_busy as f64 / total_all as f64) * 100.0;
            (pct * 10.0).round() / 10.0
        } else {
            0.0
        };

        *prev = current;
        CpuUsage { cores, overall }
    }
}

fn read_cpu_samples() -> Vec<CpuSample> {
    let content = match fs::read_to_string("/proc/stat") {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let mut samples = Vec::new();
    for line in content.lines() {
        // Match "cpu0", "cpu1", etc. but not the aggregate "cpu " line
        if line.starts_with("cpu") && line.as_bytes().get(3).is_some_and(|b| b.is_ascii_digit()) {
            let parts: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|s| s.parse().ok())
                .collect();
            if parts.len() >= 7 {
                samples.push(CpuSample {
                    user: parts[0],
                    nice: parts[1],
                    system: parts[2],
                    idle: parts[3],
                    iowait: parts[4],
                    irq: parts[5],
                    softirq: parts[6],
                });
            }
        }
    }
    samples
}

#[derive(Serialize)]
pub struct MemInfo {
    pub total_kb: u64,
    pub free_kb: u64,
    pub available_kb: u64,
    pub buffers_kb: u64,
    pub cached_kb: u64,
    pub used_kb: u64,
    pub usage_pct: f64,
}

pub fn read_meminfo() -> Option<MemInfo> {
    let content = fs::read_to_string("/proc/meminfo").ok()?;
    let mut map: HashMap<String, u64> = HashMap::new();
    for line in content.lines() {
        let mut parts = line.split(':');
        let key = parts.next()?.trim().to_string();
        let val_str = parts.next()?.trim();
        let val: u64 = val_str.split_whitespace().next()?.parse().ok()?;
        map.insert(key, val);
    }
    let total = *map.get("MemTotal")?;
    let free = *map.get("MemFree").unwrap_or(&0);
    let available = *map.get("MemAvailable").unwrap_or(&free);
    let buffers = *map.get("Buffers").unwrap_or(&0);
    let cached = *map.get("Cached").unwrap_or(&0);
    let used = total.saturating_sub(available);
    let usage_pct = if total > 0 {
        ((used as f64 / total as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    Some(MemInfo {
        total_kb: total,
        free_kb: free,
        available_kb: available,
        buffers_kb: buffers,
        cached_kb: cached,
        used_kb: used,
        usage_pct,
    })
}

#[derive(Serialize)]
pub struct DeviceInfo {
    pub hostname: String,
    pub uptime_secs: u64,
    pub load_avg: [f64; 3],
    pub kernel: String,
}

pub fn read_device_info() -> DeviceInfo {
    let hostname = fs::read_to_string("/proc/sys/kernel/hostname")
        .unwrap_or_default()
        .trim()
        .to_string();

    let uptime_str = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let uptime_secs = uptime_str
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;

    let loadavg_str = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let parts: Vec<f64> = loadavg_str
        .split_whitespace()
        .take(3)
        .filter_map(|s| s.parse().ok())
        .collect();
    let load_avg = [
        parts.first().copied().unwrap_or(0.0),
        parts.get(1).copied().unwrap_or(0.0),
        parts.get(2).copied().unwrap_or(0.0),
    ];

    let kernel = fs::read_to_string("/proc/version")
        .unwrap_or_default()
        .trim()
        .to_string();

    DeviceInfo {
        hostname,
        uptime_secs,
        load_avg,
        kernel,
    }
}

#[derive(Serialize)]
pub struct BatteryInfo {
    pub status: String,
    pub capacity: i64,
    pub voltage_uv: i64,
    pub current_ua: i64,
    pub temperature: i64,
    /// USB supply present (`power_supply/usb/online`). Status alone cannot
    /// tell "plugged in, charging paused" from "on battery".
    pub external_power: Option<bool>,
}

pub fn read_battery() -> Option<BatteryInfo> {
    let base = "/sys/class/power_supply/battery";
    let read_str = |name: &str| -> String {
        fs::read_to_string(format!("{base}/{name}"))
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let read_i64 = |name: &str| -> i64 { read_str(name).parse().unwrap_or(0) };

    let status = read_str("status");
    if status.is_empty() {
        return None;
    }
    Some(BatteryInfo {
        status,
        capacity: read_i64("capacity"),
        voltage_uv: read_i64("voltage_now"),
        current_ua: read_i64("current_now"),
        temperature: read_i64("temp"),
        external_power: fs::read_to_string("/sys/class/power_supply/usb/online")
            .ok()
            .and_then(|v| match v.trim() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            }),
    })
}

// -- WAN throughput (modem data counters) --

/// Minimum spacing between counter reads. Each read is one `ubus` call, and
/// concurrent dashboard clients share it.
const SPEED_TTL: Duration = Duration::from_secs(1);
/// A previous sample older than this no longer describes the current rate (the
/// dashboard was idle), so the firmware's own one-second rate is used instead.
const SPEED_MAX_WINDOW: Duration = Duration::from_secs(10);

/// Live WAN throughput. Field names are part of the dashboard contract —
/// `web-app/src/data/api.ts::mapSpeed` reads them verbatim.
#[derive(Serialize, Clone)]
pub struct SpeedSnapshot {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_speed: f64,
    pub tx_speed: f64,
    /// Highest one-second rate the modem has seen on this data connection.
    pub max_rx_speed: f64,
    pub max_tx_speed: f64,
    pub elapsed_ms: u64,
}

/// `zwrt_data get_wwandst` "real" (current connection) counters.
#[derive(Clone, Copy)]
struct WanCounters {
    rx_bytes: u64,
    tx_bytes: u64,
    /// Bytes transferred in the modem's last one-second window.
    rx_speed: u64,
    tx_speed: u64,
    max_rx_speed: u64,
    max_tx_speed: u64,
}

/// Throughput from the modem's own data counters.
///
/// The `rmnet_*` netdev counters this used to sample miss most tethered
/// traffic: IPA hardware offload forwards it without touching the host stack
/// (on-device they read ~17x less than the modem counter). The modem's
/// `real_*` counters include offloaded traffic.
pub struct SpeedTracker {
    source: Observed<SpeedSnapshot>,
    previous: Mutex<Option<(Instant, WanCounters)>>,
}

impl SpeedTracker {
    pub fn new() -> Self {
        Self {
            source: Observed::default(),
            previous: Mutex::new(None),
        }
    }

    pub fn sample(&self) -> Sample<SpeedSnapshot> {
        self.source.read(SPEED_TTL, || {
            let current = read_wan_counters()?;
            let now = Instant::now();
            let mut previous = self.previous.safe_lock();
            let snapshot = speed_snapshot(previous.as_ref(), now, &current);
            *previous = Some((now, current));
            Ok(snapshot)
        })
    }
}

fn read_wan_counters() -> Result<WanCounters, String> {
    let stats = crate::ubus::call(
        "zwrt_data",
        "get_wwandst",
        Some(r#"{"source_module":"web","cid":1,"type":4}"#),
    )?;
    let counter = |key: &str| -> Result<u64, String> {
        match stats.get(key) {
            Some(serde_json::Value::Number(n)) => n.as_u64(),
            Some(serde_json::Value::String(s)) => s.trim().parse().ok(),
            _ => None,
        }
        .ok_or_else(|| format!("get_wwandst: {key} unavailable"))
    };
    Ok(WanCounters {
        rx_bytes: counter("real_rx_bytes")?,
        tx_bytes: counter("real_tx_bytes")?,
        rx_speed: counter("real_rx_speed")?,
        tx_speed: counter("real_tx_speed")?,
        max_rx_speed: counter("real_max_rx_speed").unwrap_or(0),
        max_tx_speed: counter("real_max_tx_speed").unwrap_or(0),
    })
}

/// Average rate since the previous sample, which smooths the modem's spiky
/// one-second figure across the dashboard's poll interval. Falls back to that
/// figure when there is no recent sample or the counters reset (reconnect).
fn speed_snapshot(
    previous: Option<&(Instant, WanCounters)>,
    now: Instant,
    current: &WanCounters,
) -> SpeedSnapshot {
    let window = previous.and_then(|(at, prev)| {
        let elapsed = now.saturating_duration_since(*at);
        (elapsed > Duration::ZERO
            && elapsed <= SPEED_MAX_WINDOW
            && current.rx_bytes >= prev.rx_bytes
            && current.tx_bytes >= prev.tx_bytes)
            .then_some((elapsed, prev))
    });
    let (rx_speed, tx_speed, elapsed_ms) = match window {
        Some((elapsed, prev)) => {
            let secs = elapsed.as_secs_f64();
            (
                (current.rx_bytes - prev.rx_bytes) as f64 / secs,
                (current.tx_bytes - prev.tx_bytes) as f64 / secs,
                elapsed.as_millis() as u64,
            )
        }
        None => (current.rx_speed as f64, current.tx_speed as f64, 1000),
    };
    SpeedSnapshot {
        rx_bytes: current.rx_bytes,
        tx_bytes: current.tx_bytes,
        rx_speed,
        tx_speed,
        max_rx_speed: (current.max_rx_speed as f64).max(rx_speed),
        max_tx_speed: (current.max_tx_speed as f64).max(tx_speed),
        elapsed_ms,
    }
}

// -- Firmware identity --

/// Retry spacing while the firmware identity cannot be read (early boot).
const FIRMWARE_RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Serialize)]
pub struct FirmwareIdentity {
    /// ZTE build, e.g. `XCBZ_HK_MU5250V1.0.0B04`.
    pub version: Option<String>,
    pub hardware: Option<String>,
}

/// Firmware build from `zwrt_zte_mdm.api get_zwrt_common_info`. It cannot
/// change without a reboot, so the first successful read is kept for the life
/// of the process.
pub struct FirmwareInfo {
    state: Mutex<(Option<FirmwareIdentity>, Option<Instant>)>,
}

impl FirmwareInfo {
    pub fn new() -> Self {
        Self {
            state: Mutex::new((None, None)),
        }
    }

    pub fn get(&self) -> Option<FirmwareIdentity> {
        let mut state = self.state.safe_lock();
        if state.0.is_some() {
            return state.0.clone();
        }
        if state.1.is_some_and(|at| at.elapsed() < FIRMWARE_RETRY) {
            return None;
        }
        state.1 = Some(Instant::now());
        let info =
            crate::ubus::call("zwrt_zte_mdm.api", "get_zwrt_common_info", Some("{}")).ok()?;
        let text = |key: &str| {
            info.get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let identity = FirmwareIdentity {
            version: text("integrate_version"),
            hardware: text("hardware_version"),
        };
        if identity.version.is_some() {
            state.0 = Some(identity.clone());
        }
        Some(identity)
    }
}

// -- Process monitor --

/// Optional services documented as safe to stop in `docs/SAFETY.md`.
///
/// This allowlist is only the first safety gate.  At runtime we also parse the
/// firmware's daemon synchronization barrier and exclude every process it
/// names.  If that file cannot be read, stopping services fails closed.
const SAFE_OPTIONAL_DAEMONS: &[&str] = &[
    "zte_topsw_tr069_sub",
    "zte_mqtt_sdk_st",
    "zte_topsw_diag",
    "zte_topsw_samba",
    "zte_topsw_nfc",
    "zte_topsw_get_brand",
    "zte_topsw_jwxk_query",
    "zte-topsw-tunnel",
    "zte_topsw_dua",
];

const DAEMON_SYNC_CONFIG: &str = "/etc/config/zte_topsw_daemon.conf";

fn parse_daemon_sync_config(content: &str) -> HashSet<String> {
    content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let columns: Vec<&str> = line.split_whitespace().collect();
            if columns.first().copied() == Some("sync") && columns.len() >= 3 {
                columns.last().map(|name| (*name).to_string())
            } else {
                None
            }
        })
        .collect()
}

fn protected_daemons(path: &str) -> Result<HashSet<String>, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("cannot verify firmware daemon safety barrier: {e}"))?;
    let protected = parse_daemon_sync_config(&content);
    if protected.is_empty() {
        return Err("firmware daemon safety barrier contained no sync entries".to_string());
    }
    Ok(protected)
}

/// The allowlist entry for `name`, unless the live barrier protects it.
fn allowlisted_service(name: &str, protected: &HashSet<String>) -> Option<&'static str> {
    SAFE_OPTIONAL_DAEMONS
        .iter()
        .copied()
        .find(|service| *service == name)
        .filter(|service| !protected.contains(*service))
}

fn is_safe_optional_daemon(name: &str, protected: &HashSet<String>) -> bool {
    allowlisted_service(name, protected).is_some()
}

#[derive(Serialize, Clone)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f64,
    pub rss_kb: u64,
    pub state: String,
    pub is_bloat: bool,
}

#[derive(Serialize, Clone)]
pub struct ProcessListResult {
    pub processes: Vec<ProcessEntry>,
    pub total_count: usize,
    pub bloat_count: usize,
    pub bloat_cpu_pct: f64,
    pub bloat_rss_kb: u64,
}

#[derive(Serialize)]
pub struct KilledProcess {
    pub pid: u32,
    pub name: String,
}

/// A process that was not stopped, and why (`SKIP_*`).
#[derive(Serialize)]
pub struct SkippedProcess {
    pub pid: u32,
    pub name: String,
    pub reason: &'static str,
}

#[derive(Serialize)]
pub struct KillBloatResult {
    /// Processes confirmed gone, with no new instance of their service.
    pub killed: Vec<KilledProcess>,
    pub skipped: Vec<SkippedProcess>,
    pub freed_rss_kb: u64,
}

pub struct ProcessTracker {
    prev: Mutex<(HashMap<u32, u64>, u64)>,
    cache: Mutex<(std::time::Instant, Option<ProcessListResult>)>,
}

impl ProcessTracker {
    pub fn new() -> Self {
        Self {
            prev: Mutex::new((HashMap::new(), 0)),
            cache: Mutex::new((std::time::Instant::now(), None)),
        }
    }

    /// Drop the cached list so the next read shows a change just made.
    pub fn invalidate(&self) {
        self.cache.safe_lock().1 = None;
    }

    pub fn sample(&self) -> ProcessListResult {
        {
            let cache = self.cache.safe_lock();
            if let Some(ref result) = cache.1 {
                if cache.0.elapsed().as_secs() < 3 {
                    return result.clone();
                }
            }
        }
        let result = self.sample_fresh();
        *self.cache.safe_lock() = (std::time::Instant::now(), Some(result.clone()));
        result
    }

    fn sample_fresh(&self) -> ProcessListResult {
        // An unreadable or malformed barrier deliberately produces no
        // stop-eligible processes in the UI.
        let protected = protected_daemons(DAEMON_SYNC_CONFIG).ok();
        let total_ticks = read_total_cpu_ticks();
        let mut prev = self.prev.safe_lock();
        let (prev_per_pid, prev_total) = &*prev;
        let dt = total_ticks.saturating_sub(*prev_total);

        let mut entries: Vec<ProcessEntry> = Vec::new();
        let mut new_per_pid: HashMap<u32, u64> = HashMap::new();

        let proc_dir = match fs::read_dir("/proc") {
            Ok(d) => d,
            Err(_) => {
                return ProcessListResult {
                    processes: Vec::new(),
                    total_count: 0,
                    bloat_count: 0,
                    bloat_cpu_pct: 0.0,
                    bloat_rss_kb: 0,
                };
            }
        };

        for entry in proc_dir.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let pid: u32 = match name_str.parse() {
                Ok(p) => p,
                Err(_) => continue,
            };

            let stat_path = format!("/proc/{pid}/stat");
            let stat_str = match fs::read_to_string(&stat_path) {
                Ok(s) => s,
                Err(_) => continue,
            };

            // Parse /proc/PID/stat — comm is in parens, fields after closing paren
            let comm_start = match stat_str.find('(') {
                Some(i) => i + 1,
                None => continue,
            };
            let comm_end = match stat_str.rfind(')') {
                Some(i) => i,
                None => continue,
            };
            let comm = stat_str[comm_start..comm_end].to_string();
            let after_comm = &stat_str[comm_end + 2..]; // skip ") "
            let fields: Vec<&str> = after_comm.split_whitespace().collect();
            // fields[0]=state, fields[11]=utime, fields[12]=stime, fields[21]=rss(pages)
            if fields.len() < 22 {
                continue;
            }
            let state_char = fields[0].to_string();
            let utime: u64 = fields[11].parse().unwrap_or(0);
            let stime: u64 = fields[12].parse().unwrap_or(0);
            let proc_ticks = utime + stime;
            let rss_pages: u64 = fields[21].parse().unwrap_or(0);
            let rss_kb = rss_pages * 4; // page size = 4K

            // CPU% delta
            let cpu_pct = if dt > 0 {
                let prev_ticks = prev_per_pid.get(&pid).copied().unwrap_or(proc_ticks);
                let dp = proc_ticks.saturating_sub(prev_ticks);
                let pct = (dp as f64 / dt as f64) * 100.0;
                (pct * 10.0).round() / 10.0
            } else {
                0.0
            };

            new_per_pid.insert(pid, proc_ticks);

            // Read cmdline for better name matching
            let cmdline_name = fs::read_to_string(format!("/proc/{pid}/cmdline"))
                .ok()
                .and_then(|s| {
                    let clean = s.replace('\0', " ");
                    let first = clean.split_whitespace().next()?.to_string();
                    let basename = first.rsplit('/').next().unwrap_or(&first).to_string();
                    if basename.is_empty() {
                        None
                    } else {
                        Some(basename)
                    }
                });

            let display_name = cmdline_name.as_deref().unwrap_or(&comm);
            let is_bloat = protected
                .as_ref()
                .is_some_and(|names| is_safe_optional_daemon(display_name, names));

            let state_desc = match state_char.as_str() {
                "R" => "running",
                "S" => "sleeping",
                "D" => "disk",
                "Z" => "zombie",
                "T" => "stopped",
                _ => "other",
            };

            entries.push(ProcessEntry {
                pid,
                name: display_name.to_string(),
                cpu_pct,
                rss_kb,
                state: state_desc.to_string(),
                is_bloat,
            });
        }

        // Update stored state
        *prev = (new_per_pid, total_ticks);

        // Sort by CPU% desc
        entries.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let total_count = entries.len();
        let bloat_count = entries.iter().filter(|e| e.is_bloat).count();
        let bloat_cpu_pct = entries
            .iter()
            .filter(|e| e.is_bloat)
            .map(|e| e.cpu_pct)
            .sum::<f64>();
        let bloat_cpu_pct = (bloat_cpu_pct * 10.0).round() / 10.0;
        let bloat_rss_kb: u64 = entries
            .iter()
            .filter(|e| e.is_bloat)
            .map(|e| e.rss_kb)
            .sum();

        // Keep top 50
        entries.truncate(50);

        ProcessListResult {
            processes: entries,
            total_count,
            bloat_count,
            bloat_cpu_pct,
            bloat_rss_kb,
        }
    }
}

fn read_total_cpu_ticks() -> u64 {
    let content = match fs::read_to_string("/proc/stat") {
        Ok(c) => c,
        Err(_) => return 0,
    };
    for line in content.lines() {
        if line.starts_with("cpu ") {
            return line
                .split_whitespace()
                .skip(1)
                .filter_map(|s| s.parse::<u64>().ok())
                .sum();
        }
    }
    0
}

/// How long a stop may take before a process that is still running is
/// reported as such. procd sends SIGTERM and follows with SIGKILL after its
/// 5 s `term_timeout`.
const STOP_POLLS: u32 = 28;
const STOP_POLL: Duration = Duration::from_millis(250);
/// After the targets have exited, how long to wait before looking for a new
/// instance of the same service (a supervisor that brought it back).
const RESTART_SETTLE: Duration = Duration::from_secs(1);
const INIT_DIR: &str = "/etc/init.d";

/// `skipped[].reason` values. Part of the dashboard contract.
const SKIP_PROTECTED: &str = "protected";
const SKIP_NOT_RUNNING: &str = "not_running";
const SKIP_STOP_FAILED: &str = "stop_failed";
const SKIP_STILL_RUNNING: &str = "still_running";
const SKIP_RESTARTED: &str = "restarted";

/// The process table and the two ways of stopping a service, behind a trait
/// so the stop sequence can be tested without a device.
trait ServiceControl {
    /// Every live process as (pid, name, rss_kb).
    fn processes(&self) -> Vec<(u32, String, u64)>;
    /// Name and RSS of one live process; `None` once it has exited.
    fn process(&self, pid: u32) -> Option<(String, u64)>;
    fn has_init_script(&self, service: &'static str) -> bool;
    /// `/etc/init.d/<service> stop`: procd removes the instance, so it is not
    /// respawned. The service stays enabled and starts again on the next boot.
    fn init_stop(&self, service: &'static str) -> Result<(), String>;
    fn terminate(&self, pid: u32) -> Result<(), String>;
    fn sleep(&self, duration: Duration);
}

struct ProcServices;

impl ServiceControl for ProcServices {
    fn processes(&self) -> Vec<(u32, String, u64)> {
        let Ok(proc_dir) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        proc_dir
            .flatten()
            .filter_map(|entry| {
                let pid: u32 = entry.file_name().to_string_lossy().parse().ok()?;
                let (name, rss) = read_proc_name_rss(pid)?;
                Some((pid, name, rss))
            })
            .collect()
    }

    fn process(&self, pid: u32) -> Option<(String, u64)> {
        read_proc_name_rss(pid)
    }

    fn has_init_script(&self, service: &'static str) -> bool {
        Path::new(INIT_DIR).join(service).is_file()
    }

    fn init_stop(&self, service: &'static str) -> Result<(), String> {
        let output = Command::new(Path::new(INIT_DIR).join(service))
            .arg("stop")
            .bounded_output()
            .map_err(|e| format!("{INIT_DIR}/{service} stop: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "{INIT_DIR}/{service} stop: {} {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    fn terminate(&self, pid: u32) -> Result<(), String> {
        if unsafe { libc::kill(pid as i32, libc::SIGTERM) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error().to_string())
        }
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Stop optional daemons and report only what actually ended. If `pids` is
/// None, stop every running allowlisted process. The firmware sync barrier is
/// always authoritative.
pub fn kill_bloat(pids: Option<&[u32]>) -> Result<KillBloatResult, String> {
    let protected = protected_daemons(DAEMON_SYNC_CONFIG)?;
    Ok(stop_optional_daemons(&ProcServices, &protected, pids))
}

fn stop_optional_daemons(
    ctl: &impl ServiceControl,
    protected: &HashSet<String>,
    pids: Option<&[u32]>,
) -> KillBloatResult {
    let mut killed = Vec::new();
    let mut skipped = Vec::new();
    let mut freed_rss_kb: u64 = 0;
    let skip = |skipped: &mut Vec<SkippedProcess>, pid: u32, name: &str, reason| {
        skipped.push(SkippedProcess {
            pid,
            name: name.to_string(),
            reason,
        });
    };

    let before = ctl.processes();
    let requested: Vec<(u32, String, u64)> = match pids {
        Some(list) => {
            let mut seen = HashSet::new();
            list.iter()
                .filter(|pid| seen.insert(**pid))
                .filter_map(|&pid| match before.iter().find(|(p, _, _)| *p == pid) {
                    Some(entry) => Some(entry.clone()),
                    None => {
                        skip(&mut skipped, pid, "", SKIP_NOT_RUNNING);
                        None
                    }
                })
                .collect()
        }
        None => before
            .iter()
            .filter(|(_, name, _)| allowlisted_service(name, protected).is_some())
            .cloned()
            .collect(),
    };

    // Group by allowlisted service. The service name used from here on comes
    // from the allowlist constant, never from /proc.
    let mut services: Vec<(&'static str, Vec<(u32, u64)>)> = Vec::new();
    for (pid, name, rss) in requested {
        let Some(service) = allowlisted_service(&name, protected) else {
            skip(&mut skipped, pid, &name, SKIP_PROTECTED);
            continue;
        };
        match services.iter_mut().find(|(s, _)| *s == service) {
            Some((_, procs)) => procs.push((pid, rss)),
            None => services.push((service, vec![(pid, rss)])),
        }
    }

    let mut pending: Vec<(u32, &'static str, u64)> = Vec::new();
    for (service, procs) in services {
        if ctl.has_init_script(service) {
            match ctl.init_stop(service) {
                // Stopping the service ends every instance of it, so account
                // for all of them, not only the requested PIDs.
                Ok(()) => pending.extend(
                    before
                        .iter()
                        .filter(|(_, name, _)| name == service)
                        .map(|(pid, _, rss)| (*pid, service, *rss)),
                ),
                Err(error) => {
                    eprintln!("[kill_bloat] {error}");
                    for (pid, _) in procs {
                        skip(&mut skipped, pid, service, SKIP_STOP_FAILED);
                    }
                }
            }
            continue;
        }
        for (pid, rss) in procs {
            // Re-check the name right before signalling: guards PID reuse
            // since the scan.
            if ctl.process(pid).map(|(name, _)| name == service) != Some(true) {
                skip(&mut skipped, pid, service, SKIP_NOT_RUNNING);
                continue;
            }
            match ctl.terminate(pid) {
                Ok(()) => pending.push((pid, service, rss)),
                Err(error) => {
                    eprintln!("[kill_bloat] SIGTERM {service} ({pid}): {error}");
                    skip(&mut skipped, pid, service, SKIP_STOP_FAILED);
                }
            }
        }
    }

    let mut exited = Vec::new();
    let mut polls = 0;
    loop {
        pending.retain(|&(pid, service, rss)| {
            let alive = ctl.process(pid).is_some_and(|(name, _)| name == service);
            if !alive {
                exited.push((pid, service, rss));
            }
            alive
        });
        if pending.is_empty() || polls == STOP_POLLS {
            break;
        }
        ctl.sleep(STOP_POLL);
        polls += 1;
    }
    for (pid, service, _) in pending {
        skip(&mut skipped, pid, service, SKIP_STILL_RUNNING);
    }

    if !exited.is_empty() {
        ctl.sleep(RESTART_SETTLE);
        let after = ctl.processes();
        for (pid, service, rss) in exited {
            let restarted = after
                .iter()
                .any(|(p, name, _)| name == service && !before.iter().any(|(old, _, _)| old == p));
            if restarted {
                skip(&mut skipped, pid, service, SKIP_RESTARTED);
            } else {
                freed_rss_kb += rss;
                killed.push(KilledProcess {
                    pid,
                    name: service.to_string(),
                });
            }
        }
    }

    KillBloatResult {
        killed,
        skipped,
        freed_rss_kb,
    }
}

/// Name and RSS of a live process. Zombies count as exited.
fn read_proc_name_rss(pid: u32) -> Option<(String, u64)> {
    let stat_str = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let comm_end = stat_str.rfind(')')?;
    let after_comm = stat_str.get(comm_end + 2..)?;
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    if fields.first().copied() == Some("Z") {
        return None;
    }
    let rss_pages: u64 = fields.get(21)?.parse().ok()?;

    let name = fs::read_to_string(format!("/proc/{pid}/cmdline"))
        .ok()
        .and_then(|s| {
            let clean = s.replace('\0', " ");
            let first = clean.split_whitespace().next()?.to_string();
            let basename = first.rsplit('/').next().unwrap_or(&first).to_string();
            if basename.is_empty() {
                None
            } else {
                Some(basename)
            }
        })
        .unwrap_or_else(|| {
            let comm_start = stat_str.find('(').unwrap_or(0) + 1;
            stat_str[comm_start..comm_end].to_string()
        });

    Some((name, rss_pages * 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These payloads are consumed directly by the dashboard, so their key sets
    /// are a contract. Renaming a field here means updating
    /// `web-app/src/data/api.ts` and `web-app/tools/mock_agent.py` in lockstep —
    /// silent drift between the two is what broke Home throughput and the
    /// process list before.
    fn keys(v: &serde_json::Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().expect("object").keys().cloned().collect();
        k.sort();
        k
    }

    #[test]
    fn speed_snapshot_shape_is_stable() {
        let snap = SpeedSnapshot {
            rx_bytes: 1,
            tx_bytes: 2,
            rx_speed: 3.0,
            tx_speed: 4.0,
            max_rx_speed: 5.0,
            max_tx_speed: 6.0,
            elapsed_ms: 7,
        };
        let v = serde_json::to_value(&snap).unwrap();
        assert_eq!(
            keys(&v).iter().map(String::as_str).collect::<Vec<_>>(),
            [
                "elapsed_ms",
                "max_rx_speed",
                "max_tx_speed",
                "rx_bytes",
                "rx_speed",
                "tx_bytes",
                "tx_speed",
            ]
        );
    }

    fn counters(rx_bytes: u64, tx_bytes: u64) -> WanCounters {
        WanCounters {
            rx_bytes,
            tx_bytes,
            rx_speed: 7,
            tx_speed: 3,
            max_rx_speed: 1_000,
            max_tx_speed: 500,
        }
    }

    #[test]
    fn speed_is_averaged_over_the_sample_window() {
        let then = Instant::now();
        let now = then + Duration::from_secs(2);
        let snap = speed_snapshot(
            Some(&(then, counters(1_000, 100))),
            now,
            &counters(9_000, 700),
        );
        assert_eq!(snap.rx_speed, 4_000.0);
        assert_eq!(snap.tx_speed, 300.0);
        assert_eq!(snap.elapsed_ms, 2_000);
        // A window average above the modem's recorded peak raises the peak.
        assert_eq!(snap.max_rx_speed, 4_000.0);
        assert_eq!(snap.max_tx_speed, 500.0);
    }

    #[test]
    fn speed_falls_back_to_modem_rate_without_a_usable_window() {
        let then = Instant::now();
        let current = counters(9_000, 700);
        // First sample, stale sample, and counters reset by a reconnect.
        for previous in [
            None,
            Some((then, counters(1_000, 100))),
            Some((then + Duration::from_secs(29), counters(50_000, 100))),
        ] {
            let snap = speed_snapshot(previous.as_ref(), then + Duration::from_secs(30), &current);
            assert_eq!((snap.rx_speed, snap.tx_speed), (7.0, 3.0));
        }
    }

    #[test]
    fn process_list_shape_is_stable() {
        let result = ProcessListResult {
            processes: vec![ProcessEntry {
                pid: 1,
                name: "init".to_string(),
                cpu_pct: 0.5,
                rss_kb: 1200,
                state: "sleeping".to_string(),
                is_bloat: false,
            }],
            total_count: 1,
            bloat_count: 0,
            bloat_cpu_pct: 0.0,
            bloat_rss_kb: 0,
        };
        let v = serde_json::to_value(&result).unwrap();
        assert_eq!(
            keys(&v).iter().map(String::as_str).collect::<Vec<_>>(),
            [
                "bloat_count",
                "bloat_cpu_pct",
                "bloat_rss_kb",
                "processes",
                "total_count",
            ]
        );
        assert_eq!(
            keys(&v["processes"][0])
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["cpu_pct", "is_bloat", "name", "pid", "rss_kb", "state"]
        );
    }

    #[test]
    fn daemon_sync_parser_only_accepts_active_sync_rows() {
        let parsed = parse_daemon_sync_config(
            "# comment\nsync ALL zte_router\n sync  ALL  zte_topsw_wms \nstart ALL ignored\n",
        );
        assert_eq!(parsed.len(), 2);
        assert!(parsed.contains("zte_router"));
        assert!(parsed.contains("zte_topsw_wms"));
    }

    #[test]
    fn optional_daemon_must_not_cross_firmware_barrier() {
        let protected = HashSet::from(["zte_topsw_diag".to_string(), "zte_topsw_wms".to_string()]);
        assert!(!is_safe_optional_daemon("zte_topsw_diag", &protected));
        assert!(!is_safe_optional_daemon("zte_topsw_wms", &protected));
        assert!(is_safe_optional_daemon("zte_topsw_samba", &protected));
        assert!(!is_safe_optional_daemon(
            "zte_topsw_fota_result",
            &protected
        ));
        assert!(!is_safe_optional_daemon("zte_smart_manage", &protected));
    }

    #[derive(Clone, Copy)]
    enum Reaction {
        Exits,
        IgnoresTerm,
        Respawns,
        StopFails,
    }

    struct FakeServices {
        table: std::cell::RefCell<Vec<(u32, String, u64)>>,
        init_scripts: Vec<&'static str>,
        reactions: HashMap<&'static str, Reaction>,
        calls: std::cell::RefCell<Vec<String>>,
        sleeps: std::cell::Cell<u32>,
    }

    impl FakeServices {
        fn new(procs: &[(u32, &str, u64)]) -> Self {
            Self {
                table: std::cell::RefCell::new(
                    procs
                        .iter()
                        .map(|(pid, name, rss)| (*pid, name.to_string(), *rss))
                        .collect(),
                ),
                init_scripts: Vec::new(),
                reactions: HashMap::new(),
                calls: std::cell::RefCell::new(Vec::new()),
                sleeps: std::cell::Cell::new(0),
            }
        }

        fn service(mut self, name: &'static str, init: bool, reaction: Reaction) -> Self {
            if init {
                self.init_scripts.push(name);
            }
            self.reactions.insert(name, reaction);
            self
        }

        /// Apply the service's reaction to `pids` (all of its instances for
        /// an init-script stop).
        fn react(&self, name: &str, pids: &[u32]) -> Result<(), String> {
            let reaction = self.reactions.get(name).copied().unwrap_or(Reaction::Exits);
            let mut table = self.table.borrow_mut();
            match reaction {
                Reaction::Exits => table.retain(|(pid, _, _)| !pids.contains(pid)),
                Reaction::IgnoresTerm => {}
                Reaction::Respawns => {
                    table.retain(|(pid, _, _)| !pids.contains(pid));
                    table.push((9000 + pids[0], name.to_string(), 1000));
                }
                Reaction::StopFails => return Err("exit 1".to_string()),
            }
            Ok(())
        }
    }

    impl ServiceControl for FakeServices {
        fn processes(&self) -> Vec<(u32, String, u64)> {
            self.table.borrow().clone()
        }
        fn process(&self, pid: u32) -> Option<(String, u64)> {
            self.table
                .borrow()
                .iter()
                .find(|(p, _, _)| *p == pid)
                .map(|(_, name, rss)| (name.clone(), *rss))
        }
        fn has_init_script(&self, service: &'static str) -> bool {
            self.init_scripts.contains(&service)
        }
        fn init_stop(&self, service: &'static str) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("init {service}"));
            let pids: Vec<u32> = self
                .table
                .borrow()
                .iter()
                .filter(|(_, name, _)| name == service)
                .map(|(pid, _, _)| *pid)
                .collect();
            self.react(service, &pids)
        }
        fn terminate(&self, pid: u32) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("term {pid}"));
            let name = self.process(pid).map(|(name, _)| name).unwrap_or_default();
            self.react(&name, &[pid])
        }
        fn sleep(&self, _duration: Duration) {
            self.sleeps.set(self.sleeps.get() + 1);
        }
    }

    fn barrier() -> HashSet<String> {
        HashSet::from(["zte_router".to_string(), "zte_topsw_tr069_sub".to_string()])
    }

    fn names<T>(list: &[T], f: impl Fn(&T) -> String) -> Vec<String> {
        list.iter().map(f).collect()
    }

    #[test]
    fn init_script_services_stop_through_init_and_the_rest_by_signal() {
        let ctl = FakeServices::new(&[
            (100, "zte_topsw_diag", 7000),
            (200, "zte_topsw_dua", 5000),
            (300, "zte_router", 6000),
            (400, "zte_topsw_tr069_sub", 4000),
        ])
        .service("zte_topsw_diag", true, Reaction::Exits)
        .service("zte_topsw_dua", false, Reaction::Exits);

        let result = stop_optional_daemons(&ctl, &barrier(), None);

        assert_eq!(*ctl.calls.borrow(), ["init zte_topsw_diag", "term 200"]);
        assert_eq!(
            names(&result.killed, |k| format!("{}:{}", k.pid, k.name)),
            ["100:zte_topsw_diag", "200:zte_topsw_dua"]
        );
        assert!(result.skipped.is_empty());
        assert_eq!(result.freed_rss_kb, 12000);
        // Barrier daemons and non-allowlisted processes are left running.
        assert!(ctl.process(300).is_some());
        assert!(ctl.process(400).is_some());
    }

    #[test]
    fn a_process_that_ignores_sigterm_is_not_reported_as_stopped() {
        let ctl = FakeServices::new(&[(200, "zte_topsw_dua", 5000)]).service(
            "zte_topsw_dua",
            false,
            Reaction::IgnoresTerm,
        );

        let result = stop_optional_daemons(&ctl, &barrier(), None);

        assert!(result.killed.is_empty());
        assert_eq!(result.freed_rss_kb, 0);
        assert_eq!(
            names(&result.skipped, |s| format!("{}:{}", s.pid, s.reason)),
            ["200:still_running"]
        );
        assert_eq!(ctl.sleeps.get(), STOP_POLLS);
    }

    #[test]
    fn a_service_brought_back_by_its_supervisor_is_reported_restarted() {
        let ctl = FakeServices::new(&[(500, "zte_topsw_samba", 1100)]).service(
            "zte_topsw_samba",
            false,
            Reaction::Respawns,
        );

        let result = stop_optional_daemons(&ctl, &barrier(), None);

        assert!(result.killed.is_empty());
        assert_eq!(
            names(&result.skipped, |s| format!("{}:{}", s.pid, s.reason)),
            ["500:restarted"]
        );
    }

    #[test]
    fn a_failed_init_stop_is_reported_and_nothing_is_signalled() {
        let ctl = FakeServices::new(&[(600, "zte_topsw_nfc", 1800)]).service(
            "zte_topsw_nfc",
            true,
            Reaction::StopFails,
        );

        let result = stop_optional_daemons(&ctl, &barrier(), None);

        assert_eq!(*ctl.calls.borrow(), ["init zte_topsw_nfc"]);
        assert_eq!(
            names(&result.skipped, |s| format!("{}:{}", s.pid, s.reason)),
            ["600:stop_failed"]
        );
    }

    #[test]
    fn explicit_pids_never_reach_protected_or_missing_processes() {
        let ctl = FakeServices::new(&[
            (300, "zte_router", 6000),
            (400, "zte_topsw_tr069_sub", 4000),
            (700, "zte_mqtt_sdk_st", 3700),
        ])
        .service("zte_mqtt_sdk_st", true, Reaction::Exits);

        let result = stop_optional_daemons(&ctl, &barrier(), Some(&[300, 400, 999, 700, 700]));

        assert_eq!(*ctl.calls.borrow(), ["init zte_mqtt_sdk_st"]);
        assert_eq!(
            names(&result.skipped, |s| format!("{}:{}", s.pid, s.reason)),
            ["999:not_running", "300:protected", "400:protected"]
        );
        assert_eq!(names(&result.killed, |k| k.pid.to_string()), ["700"]);
    }

    #[test]
    fn kill_bloat_result_shape_is_stable() {
        let v = serde_json::to_value(KillBloatResult {
            killed: vec![KilledProcess {
                pid: 1,
                name: "a".into(),
            }],
            skipped: vec![SkippedProcess {
                pid: 2,
                name: "b".into(),
                reason: SKIP_RESTARTED,
            }],
            freed_rss_kb: 3,
        })
        .unwrap();
        assert_eq!(keys(&v), ["freed_rss_kb", "killed", "skipped"]);
        assert_eq!(keys(&v["killed"][0]), ["name", "pid"]);
        assert_eq!(keys(&v["skipped"][0]), ["name", "pid", "reason"]);
    }
}
