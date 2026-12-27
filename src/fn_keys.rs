use crate::protocol::{BLADE_15_2023_PID, RAZER_VID};
use hidapi::{HidApi, HidDevice};
use std::fs::{self, File};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FnAction {
    CyclePerformanceMode,
    CycleRefreshRate,
    ToggleTouchpad,
    HardwareBrightnessChanged(u8),
    StepKeyboardBrightness(i16),
    StepScreenBrightness(i16),
}

pub struct NativeFnCombination {
    pub keys: &'static str,
    pub action_ua: &'static str,
    pub handler_note: &'static str,
}

/// Complete list of all 20 official native Fn combinations for Razer Blade 15 (RZ09-0485 / PID 670).
pub const NATIVE_FN_COMBINATIONS: &[NativeFnCombination] = &[
    NativeFnCombination {
        keys: "Fn + F1",
        action_ua: "Mute (Вимкнути / увімкнути звук)",
        handler_note: "Апаратно (Firmware) / F1 у режимі Multimedia (wpctl)",
    },
    NativeFnCombination {
        keys: "Fn + F2",
        action_ua: "Volume Down (Зменшити гучність)",
        handler_note: "Апаратно (Firmware) / F2 у режимі Multimedia (wpctl)",
    },
    NativeFnCombination {
        keys: "Fn + F3",
        action_ua: "Volume Up (Збільшити гучність)",
        handler_note: "Апаратно (Firmware) / F3 у режимі Multimedia (wpctl)",
    },
    NativeFnCombination {
        keys: "Fn + F4",
        action_ua: "Cycle Screen Mode (Режим проєціювання екрана)",
        handler_note: "Апаратно (Firmware)",
    },
    NativeFnCombination {
        keys: "Fn + F5",
        action_ua: "Previous Track (Попередній трек)",
        handler_note: "Апаратно (Firmware) / F5 у режимі Multimedia (playerctl)",
    },
    NativeFnCombination {
        keys: "Fn + F6",
        action_ua: "Play / Pause (Відтворення / Пауза)",
        handler_note: "Апаратно (Firmware) / F6 у режимі Multimedia (playerctl)",
    },
    NativeFnCombination {
        keys: "Fn + F7",
        action_ua: "Next Track (Наступний трек)",
        handler_note: "Апаратно (Firmware) / F7 у режимі Multimedia (playerctl)",
    },
    NativeFnCombination {
        keys: "Fn + F8",
        action_ua: "Dec Panel Brightness (Яскравість екрана -)",
        handler_note: "Апаратно (Firmware) / F8 у режимі Multimedia (brightnessctl)",
    },
    NativeFnCombination {
        keys: "Fn + F9",
        action_ua: "Inc Panel Brightness (Яскравість екрана +)",
        handler_note: "Апаратно (Firmware) / F9 у режимі Multimedia (brightnessctl)",
    },
    NativeFnCombination {
        keys: "Fn + F10",
        action_ua: "Keyboard Brightness Down (Яскравість підсвітки клавіатури -)",
        handler_note: "Апаратно (Firmware) + синхронізація з GUI",
    },
    NativeFnCombination {
        keys: "Fn + F11",
        action_ua: "Keyboard Brightness Up (Яскравість підсвітки клавіатури +)",
        handler_note: "Апаратно (Firmware) + синхронізація з GUI",
    },
    NativeFnCombination {
        keys: "Fn + F12",
        action_ua: "Print Screen (Знімок екрана)",
        handler_note: "Апаратно (Firmware)",
    },
    NativeFnCombination {
        keys: "Fn + P",
        action_ua: "Cycle Performance (Перемикання режиму: Balanced → Silent → Custom)",
        handler_note: "Обробляється Blade Control",
    },
    NativeFnCombination {
        keys: "Fn + R",
        action_ua: "Switch Refresh Rate (Перемикання частоти екрана: 60 Hz ↔ 240 Hz)",
        handler_note: "Обробляється Blade Control (Hyprland eDP-1)",
    },
    NativeFnCombination {
        keys: "Fn + T",
        action_ua: "Toggle Touchpad (Увімкнути / вимкнути трекпад)",
        handler_note: "Обробляється Blade Control (Hyprland device toggle)",
    },
    NativeFnCombination {
        keys: "Fn + ↑ (Up)",
        action_ua: "Page Up",
        handler_note: "Апаратно (Firmware)",
    },
    NativeFnCombination {
        keys: "Fn + ↓ (Down)",
        action_ua: "Page Down",
        handler_note: "Апаратно (Firmware)",
    },
    NativeFnCombination {
        keys: "Fn + ← (Left)",
        action_ua: "Home",
        handler_note: "Апаратно (Firmware)",
    },
    NativeFnCombination {
        keys: "Fn + → (Right)",
        action_ua: "End",
        handler_note: "Апаратно (Firmware)",
    },
    NativeFnCombination {
        keys: "Fn + Delete",
        action_ua: "Insert",
        handler_note: "Апаратно (Firmware)",
    },
];

static MULTIMEDIA_PRIMARY_ENABLED: AtomicBool = AtomicBool::new(false);
static FN_HELD_GLOBAL: AtomicBool = AtomicBool::new(false);
static HOOK_ACTIONS: OnceLock<Mutex<Vec<FnAction>>> = OnceLock::new();
static START_TIME: OnceLock<Instant> = OnceLock::new();
static LAST_P_MS: AtomicU64 = AtomicU64::new(0);
static LAST_R_MS: AtomicU64 = AtomicU64::new(0);
static LAST_T_MS: AtomicU64 = AtomicU64::new(0);
static LISTENERS_STARTED: OnceLock<()> = OnceLock::new();

fn mono_ms() -> u64 {
    START_TIME.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1000
}

fn hook_queue() -> &'static Mutex<Vec<FnAction>> {
    HOOK_ACTIONS.get_or_init(|| Mutex::new(Vec::new()))
}

fn push_action(action: FnAction) {
    if let Ok(mut q) = hook_queue().lock() {
        q.push(action);
    }
    crate::power_monitor::wake_engine();
}

fn try_fire_fn_combo(slot: &AtomicU64, action: FnAction) -> bool {
    let now = mono_ms();
    let prev = slot.load(Ordering::Relaxed);
    if now.saturating_sub(prev) >= 200 {
        slot.store(now, Ordering::Relaxed);
        push_action(action);
        true
    } else {
        false
    }
}

pub fn set_multimedia_primary_hook_state(enabled: bool) {
    MULTIMEDIA_PRIMARY_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_fn_held() -> bool {
    FN_HELD_GLOBAL.load(Ordering::SeqCst)
}

fn set_fn_held(held: bool) {
    let prev = FN_HELD_GLOBAL.swap(held, Ordering::SeqCst);
    if prev != held {
        crate::power_monitor::wake_engine();
    }
}

/// Event-driven Linux Razer Fn & Hotkey Listener:
/// 1) Blocking kernel-wait `evdev` listener on `/dev/input/event*` for Razer Blade keyboards
///    (feeds `Reactive`/`Ripple` + handles `Fn+P`, `Fn+R`, `Fn+T`, and `Fn-row` multimedia mode at 0.00% idle CPU).
/// 2) Auto-reconnecting blocking HID reader on Razer `hidraw` endpoints (Report ID 4: Fn state, Report ID 5: HW brightness).
pub struct FnEventListener;

impl FnEventListener {
    pub fn new(multimedia_primary: bool) -> Self {
        set_multimedia_primary_hook_state(multimedia_primary);
        let _ = mono_ms();

        LISTENERS_STARTED.get_or_init(|| {
            // 1) Blocking evdev keyboard listener (requires user in `input` group)
            std::thread::spawn(|| {
                evdev_keyboard_supervisor();
            });

            // 2) Auto-reconnecting blocking HID supervisor for Razer Fn & HW brightness reports
            std::thread::spawn(|| {
                let mut last_resume = crate::power_monitor::resume_epoch();
                loop {
                    let devices = open_fn_hid_endpoints();
                    if devices.is_empty() {
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }

                    let dead_flag = std::sync::Arc::new(AtomicBool::new(false));
                    let dead_pair = std::sync::Arc::new((Mutex::new(false), Condvar::new()));
                    let mut handles = Vec::with_capacity(devices.len());

                    for dev in devices {
                        let flag = std::sync::Arc::clone(&dead_flag);
                        let pair = std::sync::Arc::clone(&dead_pair);
                        handles.push(std::thread::spawn(move || {
                            read_hid_endpoint_loop(dev, &flag);
                            flag.store(true, Ordering::SeqCst);
                            let (m, cv) = &*pair;
                            if let Ok(mut d) = m.lock() {
                                *d = true;
                                cv.notify_all();
                            }
                        }));
                    }

                    loop {
                        if dead_flag.load(Ordering::SeqCst) {
                            break;
                        }
                        let cur_resume = crate::power_monitor::resume_epoch();
                        if cur_resume != last_resume {
                            last_resume = cur_resume;
                            dead_flag.store(true, Ordering::SeqCst);
                            break;
                        }
                        let (m, cv) = &*dead_pair;
                        if let Ok(guard) = m.lock() {
                            if *guard {
                                break;
                            }
                            let _ = cv.wait_timeout(guard, Duration::from_secs(3));
                        } else {
                            std::thread::sleep(Duration::from_secs(3));
                        }
                    }

                    set_fn_held(false);
                    for h in handles {
                        let _ = h.join();
                    }
                    std::thread::sleep(Duration::from_millis(400));
                }
            });
        });

        Self
    }

    pub fn poll(&mut self) -> Vec<FnAction> {
        let mut actions = Vec::new();
        if let Ok(mut q) = hook_queue().lock() {
            actions.append(&mut *q);
        }
        actions
    }
}

fn find_razer_keyboard_evdevs() -> Vec<String> {
    let mut paths = Vec::new();
    let Ok(content) = fs::read_to_string("/proc/bus/input/devices") else {
        return paths;
    };
    for block in content.split("\n\n") {
        let mut is_razer = false;
        let mut has_kbd = false;
        let mut event_name: Option<String> = None;
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("N: Name=") {
                if rest.to_ascii_lowercase().contains("razer") {
                    is_razer = true;
                }
            } else if let Some(rest) = line.strip_prefix("H: Handlers=") {
                if rest.split_whitespace().any(|t| t == "kbd") {
                    has_kbd = true;
                }
                for tok in rest.split_whitespace() {
                    if tok.starts_with("event") {
                        event_name = Some(tok.to_string());
                    }
                }
            }
        }
        if is_razer && has_kbd {
            if let Some(ev) = event_name {
                paths.push(format!("/dev/input/{ev}"));
            }
        }
    }
    paths
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxInputEvent {
    tv_sec: libc::time_t,
    tv_usec: libc::suseconds_t,
    type_: u16,
    code: u16,
    value: i32,
}

fn evdev_keyboard_supervisor() {
    const EV_KEY: u16 = 0x01;
    const KEY_P: u16 = 25;
    const KEY_R: u16 = 19;
    const KEY_T: u16 = 20;
    const KEY_LEFTCTRL: u16 = 29;
    const KEY_RIGHTCTRL: u16 = 97;
    const KEY_LEFTALT: u16 = 56;
    const KEY_RIGHTALT: u16 = 100;
    const KEY_LEFTSHIFT: u16 = 42;
    const KEY_RIGHTSHIFT: u16 = 54;
    const KEY_LEFTMETA: u16 = 125;
    const KEY_RIGHTMETA: u16 = 126;
    const KEY_F1: u16 = 59;
    const KEY_F2: u16 = 60;
    const KEY_F3: u16 = 61;
    const KEY_F5: u16 = 63;
    const KEY_F6: u16 = 64;
    const KEY_F7: u16 = 65;
    const KEY_F8: u16 = 66;
    const KEY_F9: u16 = 67;
    const KEY_F10: u16 = 68;
    const KEY_F11: u16 = 87;

    loop {
        let paths = find_razer_keyboard_evdevs();
        let mut files: Vec<File> = paths
            .iter()
            .filter_map(|p| File::open(p).ok())
            .collect();

        if files.is_empty() {
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }

        let mut mod_ctrl = false;
        let mut mod_alt = false;
        let mut mod_meta = false;
        let mut mod_shift = false;

        let ev_size = std::mem::size_of::<LinuxInputEvent>();
        let mut raw_buf = vec![0u8; ev_size];
        let mut last_resume = crate::power_monitor::resume_epoch();

        loop {
            let cur_resume = crate::power_monitor::resume_epoch();
            if cur_resume != last_resume {
                last_resume = cur_resume;
                break;
            }

            let mut pollfds: Vec<libc::pollfd> = files
                .iter()
                .map(|f| libc::pollfd {
                    fd: f.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect();

            let ret = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, 2000) };
            if ret < 0 {
                break;
            }
            if ret == 0 {
                continue;
            }

            let mut any_error = false;
            for (idx, pfd) in pollfds.iter().enumerate() {
                if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                    any_error = true;
                    break;
                }
                if (pfd.revents & libc::POLLIN) != 0 {
                    if files[idx].read_exact(&mut raw_buf).is_err() {
                        any_error = true;
                        break;
                    }
                    let ev: LinuxInputEvent =
                        unsafe { std::ptr::read_unaligned(raw_buf.as_ptr() as *const LinuxInputEvent) };
                    if ev.type_ != EV_KEY {
                        continue;
                    }
                    let is_down = ev.value == 1;
                    let is_up = ev.value == 0;
                    if !is_down && !is_up {
                        continue; // ignore key-repeat (value == 2)
                    }

                    match ev.code {
                        KEY_LEFTCTRL | KEY_RIGHTCTRL => mod_ctrl = is_down,
                        KEY_LEFTALT | KEY_RIGHTALT => mod_alt = is_down,
                        KEY_LEFTMETA | KEY_RIGHTMETA => mod_meta = is_down,
                        KEY_LEFTSHIFT | KEY_RIGHTSHIFT => mod_shift = is_down,
                        _ => {}
                    }

                    crate::effects_io::record_linux_key_event(ev.code, is_down);

                    if is_down {
                        let mods_no_shift = mod_ctrl || mod_alt || mod_meta;
                        if FN_HELD_GLOBAL.load(Ordering::SeqCst) && !mods_no_shift {
                            match ev.code {
                                KEY_P => {
                                    let _ = try_fire_fn_combo(
                                        &LAST_P_MS,
                                        FnAction::CyclePerformanceMode,
                                    );
                                }
                                KEY_R => {
                                    let _ = try_fire_fn_combo(
                                        &LAST_R_MS,
                                        FnAction::CycleRefreshRate,
                                    );
                                }
                                KEY_T => {
                                    let _ = try_fire_fn_combo(
                                        &LAST_T_MS,
                                        FnAction::ToggleTouchpad,
                                    );
                                }
                                _ => {}
                            }
                        } else if MULTIMEDIA_PRIMARY_ENABLED.load(Ordering::Relaxed)
                            && !FN_HELD_GLOBAL.load(Ordering::SeqCst)
                            && !mods_no_shift
                            && !mod_shift
                        {
                            match ev.code {
                                KEY_F1 => spawn_detached("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]),
                                KEY_F2 => spawn_detached("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"]),
                                KEY_F3 => spawn_detached("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", "5%+"]),
                                KEY_F5 => spawn_detached("playerctl", &["previous"]),
                                KEY_F6 => spawn_detached("playerctl", &["play-pause"]),
                                KEY_F7 => spawn_detached("playerctl", &["next"]),
                                KEY_F8 => push_action(FnAction::StepScreenBrightness(-10)),
                                KEY_F9 => push_action(FnAction::StepScreenBrightness(10)),
                                KEY_F10 => push_action(FnAction::StepKeyboardBrightness(-17)),
                                KEY_F11 => push_action(FnAction::StepKeyboardBrightness(17)),
                                _ => {}
                            }
                        }
                    }
                }
            }
            if any_error {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn spawn_detached(bin: &str, args: &[&str]) {
    let _ = Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Opens the Razer Blade non-control HID interfaces (`interface_number != 2`, i.e. `hidraw0`/`hidraw1`)
/// that emit Report ID 0x04 (Fn held) and Report ID 0x05 (hardware keyboard brightness step).
fn open_fn_hid_endpoints() -> Vec<HidDevice> {
    let mut listeners = Vec::new();
    if let Ok(api) = HidApi::new() {
        for info in api.device_list() {
            if info.vendor_id() == RAZER_VID
                && info.product_id() == BLADE_15_2023_PID
                && info.interface_number() != 2
            {
                if let Ok(dev) = info.open_device(&api) {
                    listeners.push(dev);
                }
            }
        }
    }
    listeners
}

fn read_hid_endpoint_loop(dev: HidDevice, stop: &AtomicBool) {
    let mut buf = [0u8; 64];
    let mut consecutive_errs = 0u32;
    while !stop.load(Ordering::Relaxed) {
        match dev.read_timeout(&mut buf, 5000) {
            Ok(0) => {
                consecutive_errs = 0;
            }
            Ok(n) => {
                consecutive_errs = 0;
                let report_id = buf[0];
                match report_id {
                    // Report ID 4: razerKeyReportID (Fn key / Hypershift state)
                    0x04 => {
                        let any_nonzero = buf[1..n].iter().any(|&b| b != 0);
                        set_fn_held(any_nonzero);
                    }
                    // Report ID 5: hardwareEventReportID (Fn + F10 / Fn + F11 keyboard brightness change)
                    0x05 if n >= 3 => {
                        let event_id = buf[1];
                        let val = buf[2];
                        if event_id == 0x02 || event_id == 0x03 || event_id == 0x05 {
                            push_action(FnAction::HardwareBrightnessChanged(val));
                        }
                    }
                    _ => {}
                }
            }
            Err(_) => {
                consecutive_errs += 1;
                if consecutive_errs >= 2 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// Toggles the internal laptop touchpad on Hyprland.
pub fn trigger_touchpad_toggle() {
    crate::osd::toggle_hyprland_touchpad();
}
