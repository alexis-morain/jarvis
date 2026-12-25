// What the setup screens need to know about this computer: memory, free disk space, and whether
// Ollama already runs. Port of machine.js.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

const OLLAMA: &str = "http://127.0.0.1:11434";

fn system() -> &'static Mutex<sysinfo::System> {
    static S: OnceLock<Mutex<sysinfo::System>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(sysinfo::System::new_all()))
}

/// Free space of the disk that holds `dir` (machine.js `diskInfo`).
fn disk_info(dir: &Path) -> (Option<u64>, Option<u64>, Option<u64>) {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut target = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    // Windows canonical paths start with \\?\ : the mount points do not
    let s = target.to_string_lossy().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        target = PathBuf::from(rest);
    }
    let mut best: Option<&sysinfo::Disk> = None;
    let mut best_len = 0;
    for d in disks.list() {
        let mp = d.mount_point();
        if target.starts_with(mp) {
            let l = mp.as_os_str().len();
            if l >= best_len {
                best_len = l;
                best = Some(d);
            }
        }
    }
    let Some(d) = best else {
        return (None, None, None);
    };
    let total = d.total_space();
    let free = d.available_space();
    let free_gb = (free as f64 / 1e9).round() as u64;
    let total_gb = (total as f64 / 1e9).round() as u64;
    let used = if total > 0 {
        Some((100.0 * (1.0 - free as f64 / total as f64)).round() as u64)
    } else {
        None
    };
    (Some(free_gb), Some(total_gb), used)
}

/// Processor load since the previous call (machine.js `getCpuUsage`); null on the first one.
fn cpu_percent() -> Option<u64> {
    static FIRST: AtomicBool = AtomicBool::new(true);
    let mut sys = system().lock().ok()?;
    sys.refresh_cpu_usage();
    if FIRST.swap(false, Ordering::SeqCst) {
        return None;
    }
    Some(sys.global_cpu_usage().round().clamp(0.0, 100.0) as u64)
}

fn run(cmd: &str, args: &[&str]) -> String {
    let mut c = std::process::Command::new(cmd);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => String::new(),
    }
}

fn linux_battery() -> Option<u64> {
    let base = PathBuf::from("/sys/class/power_supply");
    for d in std::fs::read_dir(&base).ok()?.flatten() {
        let p = d.path();
        if std::fs::read_to_string(p.join("type")).ok()?.trim() != "Battery" {
            continue;
        }
        let num = |f: &str| -> f64 {
            std::fs::read_to_string(p.join(f))
                .ok()
                .and_then(|s| s.trim().parse::<f64>().ok())
                .unwrap_or(f64::NAN)
        };
        let mut pct = num("capacity");
        if pct < 0.0 || pct.is_nan() {
            for (a, b) in [("energy_now", "energy_full"), ("charge_now", "charge_full")] {
                let v = (num(a) / num(b)) * 100.0;
                if v >= 0.0 {
                    pct = v;
                    break;
                }
            }
        }
        if (0.0..=100.0).contains(&pct) {
            return Some(pct.round() as u64);
        }
    }
    None
}

fn battery_percent() -> Option<u64> {
    static CACHE: OnceLock<Mutex<(i64, Option<u64>)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((0, None)));
    let now = crate::code_sessions::now_ms();
    if let Ok(g) = cache.lock() {
        if now - g.0 < 60_000 {
            return g.1;
        }
    }
    let out = if cfg!(target_os = "linux") {
        linux_battery()
    } else {
        let text = if cfg!(target_os = "macos") {
            run("pmset", &["-g", "batt"])
        } else if cfg!(windows) {
            run(
                "powershell",
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "$b = Get-CimInstance Win32_Battery | Select-Object -First 1; if ($b) { $b.EstimatedChargeRemaining }",
                ],
            )
        } else {
            String::new()
        };
        let re = crate::regex_once::optional_regex(r"(\d+)%").unwrap();
        let re_win = crate::regex_once::optional_regex(r"(?m)^\s*(\d+)\s*$").unwrap();
        let m = if cfg!(target_os = "macos") {
            re.captures(&text)
        } else {
            re_win.captures(&text)
        };
        m.and_then(|c| c[1].parse::<u64>().ok())
            .filter(|n| *n <= 100)
    };
    if let Ok(mut g) = cache.lock() {
        *g = (now, out);
    }
    out
}

async fn ollama_status() -> Value {
    let client = reqwest::Client::new();
    let Ok(res) = client
        .get(format!("{OLLAMA}/api/tags"))
        .timeout(std::time::Duration::from_millis(1500))
        .send()
        .await
    else {
        return json!({ "running": false, "models": [] });
    };
    if !res.status().is_success() {
        return json!({ "running": false, "models": [] });
    }
    let d: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let models: Vec<String> = d
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let name = crate::js::string(m.get("name"));
            if name.is_empty() {
                crate::js::string(m.get("model"))
            } else {
                name
            }
        })
        .filter(|s| !s.is_empty())
        .collect();
    json!({ "running": true, "models": models })
}

/// Total memory in GB (Node's `os.totalmem() / 1e9`), for the local-model suggestions.
pub fn total_memory_gb() -> f64 {
    let mut sys = system().lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_memory();
    sys.total_memory() as f64 / 1e9
}

/// What the local engine costs: its memory and its share of the whole processor.
fn engine_stats(pid: u64) -> Value {
    if pid == 0 {
        return Value::Null;
    }
    let pid = sysinfo::Pid::from_u32(pid as u32);
    let mut sys = system().lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    let cores = sys.cpus().len().max(1) as f32;
    sys.process(pid).map_or(Value::Null, |p| {
        json!({ "rssMb": p.memory() / 1_048_576, "cpuPercent": (p.cpu_usage() / cores).round() })
    })
}

/// The memory in use on a Mac as Activity Monitor counts it: app memory (anonymous pages, less the
/// purgeable ones), wired and compressed. Read from `vm_stat`; None when a figure is missing.
fn mac_used_bytes(vm_stat: &str) -> Option<u64> {
    let page: u64 = vm_stat
        .lines()
        .next()?
        .split("page size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |label: &str| -> Option<u64> {
        let line = vm_stat.lines().find(|l| l.starts_with(label))?;
        line[label.len()..]
            .trim()
            .trim_end_matches('.')
            .parse()
            .ok()
    };
    let used = pages("Anonymous pages:")?
        .saturating_sub(pages("Pages purgeable:")?)
        .saturating_add(pages("Pages wired down:")?)
        .saturating_add(pages("Pages occupied by compressor:")?);
    Some(used.saturating_mul(page))
}

/// The memory still free for the gauge. On macOS sysinfo's "available" takes the compressed pages
/// away from the free ones: on a Mac that swaps it falls to 0 and the gauge showed a full memory.
/// There, what Activity Monitor does not count as used is free (`mac_used`).
fn available_bytes(total: u64, available: u64, mac_used: Option<u64>) -> u64 {
    mac_used.map_or(available, |used| total.saturating_sub(used))
}

/// What the setup screens show (machine.js `info`). `engine_pid`: the whisper engine's, 0 when it does not run.
pub async fn info(data_dir: &Path, engine_pid: u64) -> Value {
    let (free, total, used) = disk_info(data_dir);
    let mac_used = if cfg!(target_os = "macos") {
        mac_used_bytes(&run("vm_stat", &[]))
    } else {
        None
    };
    let (ram_gb, ram_available_gb, cpus) = {
        let mut sys = system().lock().unwrap_or_else(|e| e.into_inner());
        sys.refresh_memory();
        (
            (sys.total_memory() as f64 / 1e9).round() as u64,
            {
                let free = available_bytes(sys.total_memory(), sys.available_memory(), mac_used);
                (free as f64 / 1e9 * 10.0).round() / 10.0
            },
            sys.cpus().len(),
        )
    };
    let cpu = cpu_percent();
    let battery = battery_percent();
    let ollama = ollama_status().await;
    let engine = engine_stats(engine_pid);
    json!({
        "ramGb": ram_gb,
        "ramAvailableGb": ram_available_gb,
        "cpuPercent": cpu,
        "freeDiskGb": free,
        "diskTotalGb": total,
        "diskUsedPercent": used,
        "cpus": cpus,
        "batteryPercent": battery,
        "engine": engine,
        "ollama": ollama,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // vm_stat on a 24 GB Mac under load (Apple Silicon, 16 KB pages)
    const VM_STAT: &str = "Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                                   153120.
Pages active:                                 450074.
Pages inactive:                               441091.
Pages speculative:                              8329.
Pages throttled:                                   0.
Pages wired down:                             212906.
Pages purgeable:                                8150.
\"Translation faults\":                     4879028809.
File-backed pages:                            345812.
Anonymous pages:                              553682.
Pages stored in compressor:                   510699.
Pages occupied by compressor:                 254970.
Pageins:                                   178300904.
";

    #[test]
    fn a_mac_counts_its_used_memory_as_activity_monitor_does() {
        // app memory (anonymous, less purgeable) + wired + compressed
        let used = (553_682 - 8_150 + 212_906 + 254_970) * 16_384;
        assert_eq!(mac_used_bytes(VM_STAT), Some(used));
        // an Intel Mac has 4 KB pages
        let intel = VM_STAT.replace("16384 bytes", "4096 bytes");
        assert_eq!(mac_used_bytes(&intel), Some(used / 4));
        // a line missing or an empty answer: no figure rather than a wrong one
        assert_eq!(
            mac_used_bytes(&VM_STAT.replace("Anonymous pages", "Other pages")),
            None
        );
        assert_eq!(mac_used_bytes(""), None);
    }

    #[test]
    fn a_mac_that_swaps_still_has_free_memory() {
        // there sysinfo answers 0 available (free + inactive + purgeable - compressed) with 9 GB really left
        let total = 25_769_803_776;
        let used = mac_used_bytes(VM_STAT);
        assert_eq!(available_bytes(total, 0, used), total - used.unwrap());
        assert_eq!(available_bytes(total, 0, Some(total + 1)), 0);
    }

    #[test]
    fn elsewhere_the_system_says_what_is_available() {
        assert_eq!(
            available_bytes(16_000_000_000, 6_000_000_000, None),
            6_000_000_000
        );
    }
}
