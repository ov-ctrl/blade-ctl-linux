use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

static DISPLAY_ON: AtomicBool = AtomicBool::new(true);
static LID_IS_OPEN: AtomicBool = AtomicBool::new(true);
static SESSION_UNLOCKED: AtomicBool = AtomicBool::new(true);
static RESUME_EPOCH: AtomicU64 = AtomicU64::new(0);
static POWER_STATUS_EPOCH: AtomicU64 = AtomicU64::new(0);
static MONITOR_STARTED: OnceLock<()> = OnceLock::new();
static ENGINE_WAKE: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();

fn wake_pair() -> &'static (Mutex<u64>, Condvar) {
    ENGINE_WAKE.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

/// Immediately wakes the background hardware/lighting engine thread (<0.1ms latency).
pub fn wake_engine() {
    let (mtx, cvar) = wake_pair();
    if let Ok(mut gen) = mtx.lock() {
        *gen = gen.wrapping_add(1);
        cvar.notify_all();
    }
}

/// Returns current wakeup generation counter before running a tick.
pub fn engine_wake_gen() -> u64 {
    let (mtx, _) = wake_pair();
    mtx.lock().map(|g| *g).unwrap_or(0)
}

/// Sleeps up to `timeout` UNLESS `wake_engine()` was called since `seen_gen`.
pub fn wait_engine_since(seen_gen: u64, timeout: Duration) {
    if timeout.is_zero() {
        return;
    }
    let (mtx, cvar) = wake_pair();
    let Ok(guard) = mtx.lock() else {
        std::thread::sleep(timeout);
        return;
    };
    if *guard != seen_gen {
        return;
    }
    let _ = cvar.wait_timeout(guard, timeout);
}

/// Returns `true` when the laptop display is ON and lid is open, and `false` when powered OFF / lid closed.
pub fn is_display_on() -> bool {
    DISPLAY_ON.load(Ordering::Relaxed) && LID_IS_OPEN.load(Ordering::Relaxed)
}

/// Returns `true` when the desktop session is unlocked (i.e. `hyprlock` is not running).
pub fn is_session_unlocked() -> bool {
    SESSION_UNLOCKED.load(Ordering::Relaxed)
}

/// Monotonically increments whenever Linux resumes from Sleep or Hibernate (`logind PrepareForSleep(false)`).
pub fn resume_epoch() -> u64 {
    RESUME_EPOCH.load(Ordering::Relaxed)
}

/// Monotonically increments whenever UPower reports an AC/DC power status change.
pub fn power_status_epoch() -> u64 {
    POWER_STATUS_EPOCH.load(Ordering::Relaxed)
}

fn read_lid_open_sysfs() -> Option<bool> {
    let entries = fs::read_dir("/proc/acpi/button/lid").ok()?;
    for entry in entries.flatten() {
        let state_path = entry.path().join("state");
        if let Ok(txt) = fs::read_to_string(state_path) {
            let lower = txt.to_ascii_lowercase();
            if lower.contains("closed") {
                return Some(false);
            } else if lower.contains("open") {
                return Some(true);
            }
        }
    }
    None
}

fn query_hyprland_dpms_on() -> Option<bool> {
    let out = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // Any monitor with `"dpmsStatus": true` means display is active
    if text.contains("\"dpmsStatus\": true") || text.contains("\"dpmsStatus\":true") {
        Some(true)
    } else if text.contains("\"dpmsStatus\": false") || text.contains("\"dpmsStatus\":false") {
        Some(false)
    } else {
        None
    }
}

fn is_hyprlock_running() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else { continue };
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
            if comm.trim() == "hyprlock" {
                return true;
            }
        }
    }
    false
}

/// Starts event-driven Linux power/sleep/lid/DPMS monitors:
/// 1) `gdbus monitor` on `org.freedesktop.login1` for instant Sleep/Hibernate resume (`PrepareForSleep`)
/// 2) `gdbus monitor` on `org.freedesktop.UPower` for instant AC/Battery hot-plug & lid state
/// 3) Lightweight Hyprland DPMS + `hyprlock` watcher (runs every 3s)
pub fn start_display_power_monitor() {
    MONITOR_STARTED.get_or_init(|| {
        if let Some(open) = read_lid_open_sysfs() {
            LID_IS_OPEN.store(open, Ordering::Relaxed);
        }

        // 1) systemd-logind PrepareForSleep watcher (0% CPU kernel-blocked pipe)
        std::thread::spawn(|| loop {
            let child = Command::new("gdbus")
                .args([
                    "monitor",
                    "--system",
                    "--dest",
                    "org.freedesktop.login1",
                    "--object-path",
                    "/org/freedesktop/login1",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            if let Ok(mut proc) = child {
                if let Some(stdout) = proc.stdout.take() {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        if line.contains("PrepareForSleep") {
                            if line.contains("(true,)") {
                                DISPLAY_ON.store(false, Ordering::Relaxed);
                                wake_engine();
                            } else if line.contains("(false,)") {
                                DISPLAY_ON.store(true, Ordering::Relaxed);
                                if let Some(open) = read_lid_open_sysfs() {
                                    LID_IS_OPEN.store(open, Ordering::Relaxed);
                                } else {
                                    LID_IS_OPEN.store(true, Ordering::Relaxed);
                                }
                                RESUME_EPOCH.fetch_add(1, Ordering::Relaxed);
                                wake_engine();
                            }
                        }
                    }
                }
                let _ = proc.wait();
            }
            std::thread::sleep(Duration::from_secs(5));
        });

        // 2) UPower AC/Battery & Lid state watcher (0% CPU kernel-blocked pipe)
        std::thread::spawn(|| loop {
            let child = Command::new("gdbus")
                .args([
                    "monitor",
                    "--system",
                    "--dest",
                    "org.freedesktop.UPower",
                    "--object-path",
                    "/org/freedesktop/UPower",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            if let Ok(mut proc) = child {
                if let Some(stdout) = proc.stdout.take() {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        if line.contains("OnBattery") {
                            POWER_STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
                            wake_engine();
                        }
                        if line.contains("LidIsClosed") {
                            let was_on = is_display_on();
                            if line.contains("true") {
                                LID_IS_OPEN.store(false, Ordering::Relaxed);
                            } else if line.contains("false") {
                                LID_IS_OPEN.store(true, Ordering::Relaxed);
                            }
                            if is_display_on() != was_on {
                                wake_engine();
                            }
                        }
                    }
                }
                let _ = proc.wait();
            }
            std::thread::sleep(Duration::from_secs(5));
        });

        // 3) Lightweight Hyprland DPMS + hyprlock + lid fallback watcher
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_secs(3));
            let was_on = is_display_on();
            if let Some(dpms) = query_hyprland_dpms_on() {
                DISPLAY_ON.store(dpms, Ordering::Relaxed);
            }
            if let Some(open) = read_lid_open_sysfs() {
                LID_IS_OPEN.store(open, Ordering::Relaxed);
            }
            let unlocked = !is_hyprlock_running();
            let prev_unlocked = SESSION_UNLOCKED.swap(unlocked, Ordering::Relaxed);
            if !prev_unlocked && unlocked {
                RESUME_EPOCH.fetch_add(1, Ordering::Relaxed);
                wake_engine();
            } else if is_display_on() != was_on {
                wake_engine();
            }
        });
    });
}
