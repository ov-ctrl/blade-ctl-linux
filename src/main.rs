mod chroma;
mod config;
mod display;
mod effects_io;
mod fn_keys;
mod gpu;
mod osd;
mod power_monitor;
mod protocol;
mod theme;
mod tray;

use chroma::{
    draw_keyboard_canvas, is_animated_lighting_effect, render_quick_effect_matrix, ChromaLayer,
    ChromaProfile, KeyGroup, LayerEffectType, StudioTool, BLADE_15_KEYS,
};
use config::AppConfig;
use display::DisplayInfo;
use eframe::egui;
use fn_keys::{
    set_multimedia_primary_hook_state, FnAction, FnEventListener, NATIVE_FN_COMBINATIONS,
};
use protocol::{
    is_on_battery_power, BladeDevice, BoostLevel, LightingEffect, LogoMode, PerformanceMode,
    MATRIX_COLS, MATRIX_ROWS,
};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray::TrayAction;

static FAN_KICK_GEN: AtomicU64 = AtomicU64::new(0);
static POINTER_INSIDE_WINDOW: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
static AUTO_HIDE_TRIGGERED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static GUI_OPENED_AT: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static DGPU_BUSY_GLOBAL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Starts two zero-CPU event-driven watchers for the GUI window:
/// 1) Hyprland IPC `.socket2.sock` -> triggers auto-hide immediately on workspace switch (`workspace>>` / `workspacev2>>`).
/// 2) Linux `evdev` pointer/touchpad listener -> triggers auto-hide ONLY on an actual mouse/touchpad click
///    (`BTN_LEFT` / `BTN_RIGHT` / `BTN_MIDDLE`) while the cursor is outside the `blade-ctl` window
///    (moving the mouse away without clicking never closes the window, even with `follow_mouse = 1`).
fn start_auto_hide_watchers() {
    use std::io::{BufRead, BufReader, Read};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;

    let _ = GUI_OPENED_AT.set(Instant::now());
    AUTO_HIDE_TRIGGERED.store(false, Ordering::Release);

    // 1) Hyprland socket2 workspace switch watcher
    std::thread::spawn(|| {
        let Some(sig) = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE") else {
            return;
        };
        let xdg = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let sock_path = xdg
            .join("hypr")
            .join(sig)
            .join(".socket2.sock");
        let Ok(stream) = UnixStream::connect(sock_path) else {
            return;
        };
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            if line.starts_with("workspace>>") || line.starts_with("workspacev2>>") {
                if !DGPU_BUSY_GLOBAL.load(Ordering::Relaxed)
                    && GUI_OPENED_AT
                        .get()
                        .map(|t| t.elapsed() >= Duration::from_millis(300))
                        .unwrap_or(true)
                {
                    AUTO_HIDE_TRIGGERED.store(true, Ordering::Release);
                    tray::request_ui_repaint_if_visible();
                    break;
                }
            }
        }
    });

    // 2) Linux evdev mouse/touchpad click + tap-to-click watcher
    //    Triggers ONLY on physical button press (BTN_LEFT/RIGHT/MIDDLE) OR short touchpad tap
    //    (BTN_TOUCH down->up < 220ms without cursor movement) while cursor is outside the window.
    std::thread::spawn(|| {
        const EV_KEY: u16 = 0x01;
        const EV_ABS: u16 = 0x03;
        const ABS_X: u16 = 0x00;
        const ABS_Y: u16 = 0x01;
        const ABS_MT_POSITION_X: u16 = 0x35;
        const ABS_MT_POSITION_Y: u16 = 0x36;
        const BTN_LEFT: u16 = 0x110;
        const BTN_RIGHT: u16 = 0x111;
        const BTN_MIDDLE: u16 = 0x112;
        const BTN_TOUCH: u16 = 0x14a;

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct InputEvent {
            tv_sec: libc::time_t,
            tv_usec: libc::suseconds_t,
            type_: u16,
            code: u16,
            value: i32,
        }

        #[derive(Default)]
        struct TapTrack {
            down_at: Option<Instant>,
            start_x: Option<i32>,
            start_y: Option<i32>,
            moved: bool,
        }

        let mut paths = Vec::new();
        if let Ok(content) = std::fs::read_to_string("/proc/bus/input/devices") {
            for block in content.split("\n\n") {
                let mut is_pointer = false;
                let mut event_name: Option<String> = None;
                for line in block.lines() {
                    if let Some(rest) = line.strip_prefix("H: Handlers=") {
                        if rest.split_whitespace().any(|t| t.starts_with("mouse")) {
                            is_pointer = true;
                        }
                        for tok in rest.split_whitespace() {
                            if tok.starts_with("event") {
                                event_name = Some(tok.to_string());
                            }
                        }
                    }
                }
                if is_pointer {
                    if let Some(ev) = event_name {
                        paths.push(format!("/dev/input/{ev}"));
                    }
                }
            }
        }

        let mut files: Vec<std::fs::File> = paths
            .iter()
            .filter_map(|p| std::fs::File::open(p).ok())
            .collect();
        if files.is_empty() {
            return;
        }

        let mut tracks: Vec<TapTrack> = (0..files.len()).map(|_| TapTrack::default()).collect();
        let ev_size = std::mem::size_of::<InputEvent>();
        let mut raw_buf = vec![0u8; ev_size];

        loop {
            let mut pollfds: Vec<libc::pollfd> = files
                .iter()
                .map(|f| libc::pollfd {
                    fd: f.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect();

            let ret = unsafe {
                libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, 2000)
            };
            if ret <= 0 {
                continue;
            }

            for (idx, pfd) in pollfds.iter().enumerate() {
                if (pfd.revents & libc::POLLIN) != 0 {
                    if files[idx].read_exact(&mut raw_buf).is_err() {
                        continue;
                    }
                    let ev: InputEvent = unsafe {
                        std::ptr::read_unaligned(raw_buf.as_ptr() as *const InputEvent)
                    };

                    let mut clicked = false;

                    if ev.type_ == EV_KEY {
                        if ev.value == 1 && matches!(ev.code, BTN_LEFT | BTN_RIGHT | BTN_MIDDLE) {
                            clicked = true;
                        } else if ev.code == BTN_TOUCH {
                            let tr = &mut tracks[idx];
                            if ev.value == 1 {
                                tr.down_at = Some(Instant::now());
                                tr.start_x = None;
                                tr.start_y = None;
                                tr.moved = false;
                            } else if ev.value == 0 {
                                if let Some(down) = tr.down_at.take() {
                                    if !tr.moved && down.elapsed() <= Duration::from_millis(240) {
                                        clicked = true;
                                    }
                                }
                            }
                        }
                    } else if ev.type_ == EV_ABS {
                        let tr = &mut tracks[idx];
                        if tr.down_at.is_some() && !tr.moved {
                            match ev.code {
                                ABS_X | ABS_MT_POSITION_X => match tr.start_x {
                                    None => tr.start_x = Some(ev.value),
                                    Some(sx) if (ev.value - sx).abs() > 75 => tr.moved = true,
                                    _ => {}
                                },
                                ABS_Y | ABS_MT_POSITION_Y => match tr.start_y {
                                    None => tr.start_y = Some(ev.value),
                                    Some(sy) if (ev.value - sy).abs() > 75 => tr.moved = true,
                                    _ => {}
                                },
                                _ => {}
                            }
                        }
                    }

                    if clicked {
                        let grace_ok = GUI_OPENED_AT
                            .get()
                            .map(|t| t.elapsed() >= Duration::from_millis(350))
                            .unwrap_or(true);
                        if grace_ok
                            && !DGPU_BUSY_GLOBAL.load(Ordering::Relaxed)
                            && !POINTER_INSIDE_WINDOW.load(Ordering::Acquire)
                        {
                            AUTO_HIDE_TRIGGERED.store(true, Ordering::Release);
                            tray::request_ui_repaint_if_visible();
                            return;
                        }
                    }
                }
            }
        }
    });
}

const WINDOW_TITLE: &str = "Blade Control — Razer Blade 15";

#[derive(Clone)]
struct LightingSnapshot {
    version: u64,
    effect: LightingEffect,
    profile: ChromaProfile,
    rgb_color1: [u8; 3],
    rgb_color2: [u8; 3],
    effect_speed: u8,
    brightness: u8,
    logo_mode_ac: LogoMode,
    logo_mode_dc: LogoMode,
    two_mode_logo: bool,
    off_on_display_off: bool,
}

impl LightingSnapshot {
    fn active_logo(&self, on_battery: bool) -> LogoMode {
        if self.two_mode_logo && on_battery {
            self.logo_mode_dc
        } else {
            self.logo_mode_ac
        }
    }
}

#[derive(Clone)]
struct SharedCore {
    device: Arc<Mutex<Option<BladeDevice>>>,
    lighting_snapshot: Arc<Mutex<LightingSnapshot>>,
    shared_config: Arc<Mutex<(AppConfig, bool)>>,
    live_rpms: Arc<Mutex<(Option<u16>, Option<u16>)>>,
    init_status: Arc<Mutex<(Option<(u8, u8)>, Option<u8>, String, bool)>>,
}

struct BladeApp {
    device: Arc<Mutex<Option<BladeDevice>>>,
    lighting_snapshot: Arc<Mutex<LightingSnapshot>>,
    shared_config: Arc<Mutex<(AppConfig, bool)>>,
    live_rpms: Arc<Mutex<(Option<u16>, Option<u16>)>>,
    firmware: Option<(u8, u8)>,
    device_mode: Option<u8>,
    on_battery: bool,
    config: AppConfig,
    display_info: Option<DisplayInfo>,
    dgpu_state: gpu::DgpuState,
    dgpu_busy: Arc<std::sync::atomic::AtomicBool>,
    dgpu_result: Arc<Mutex<Option<Result<gpu::DgpuState, String>>>>,
    fan1_live_rpm: Option<u16>,
    fan2_live_rpm: Option<u16>,
    // G-Helper expandable drawers
    show_fans_power_drawer: bool,
    show_chroma_studio_drawer: bool,
    show_fn_hotkeys_drawer: bool,
    // Chroma Studio state
    studio_tool: StudioTool,
    brush_color: [u8; 3],
    key_selection: [[bool; MATRIX_COLS]; MATRIX_ROWS],
    selected_layer_idx: usize,
    // App state
    status_msg: String,
    status_is_err: bool,
    last_telemetry_poll: Instant,
    razer_conflict_detected: bool,
    needs_bottom_right_snap: bool,
    focus_on_first_frame: bool,
    osd_ready: bool,
}

fn init_core_engine() -> SharedCore {
    let first_run_ever = !AppConfig::exists_on_disk();
    let config = AppConfig::load();
    let display_info = display::get_display_info().ok();
    power_monitor::start_display_power_monitor();
    let tray_bg_modes = tray::spawn_tray_thread(WINDOW_TITLE);
    let fn_listener = FnEventListener::new(config.fn_multimedia_primary);
    let now = Instant::now();
    let on_battery = is_on_battery_power();

    let mut key_selection = [[false; MATRIX_COLS]; MATRIX_ROWS];
    for k in BLADE_15_KEYS {
        key_selection[k.dev_row][k.dev_col] = true;
    }

    let p_idx = config
        .active_chroma_profile
        .min(config.chroma_profiles.len().saturating_sub(1));
    let initial_snapshot = LightingSnapshot {
        version: 1,
        effect: config.lighting_effect,
        profile: config.chroma_profiles[p_idx].clone(),
        rgb_color1: config.rgb_color1,
        rgb_color2: config.rgb_color2,
        effect_speed: config.effect_speed,
        brightness: config.brightness,
        logo_mode_ac: config.logo_mode,
        logo_mode_dc: config.logo_mode_battery,
        two_mode_logo: config.two_mode_logo,
        off_on_display_off: config.off_on_display_off,
    };

    let device = Arc::new(Mutex::new(None));
    let lighting_snapshot = Arc::new(Mutex::new(initial_snapshot));
    let shared_config = Arc::new(Mutex::new((config.clone(), false)));
    let live_rpms = Arc::new(Mutex::new((None, None)));

    let mut boot_app = BladeApp {
        device: Arc::clone(&device),
        lighting_snapshot: Arc::clone(&lighting_snapshot),
        shared_config: Arc::clone(&shared_config),
        live_rpms: Arc::clone(&live_rpms),
        firmware: None,
        device_mode: None,
        on_battery,
        config: config.clone(),
        display_info,
        dgpu_state: gpu::get_dgpu_state(),
        dgpu_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        dgpu_result: Arc::new(Mutex::new(None)),
        fan1_live_rpm: None,
        fan2_live_rpm: None,
        show_fans_power_drawer: false,
        show_chroma_studio_drawer: false,
        show_fn_hotkeys_drawer: false,
        studio_tool: StudioTool::Select,
        brush_color: [68, 214, 44],
        key_selection,
        selected_layer_idx: 0,
        status_msg: "Ready".to_string(),
        status_is_err: false,
        last_telemetry_poll: now,
        razer_conflict_detected: check_razer_processes_running(),
        needs_bottom_right_snap: false,
        focus_on_first_frame: false,
        osd_ready: false,
    };

    boot_app.connect_device(first_run_ever);

    if let Some(saved_hz) = boot_app.config.refresh_rate_hz {
        let needs_hz_apply = boot_app
            .display_info
            .as_ref()
            .map(|info| info.current_hz != saved_hz && info.available_hz.contains(&saved_hz))
            .unwrap_or(false);
        if needs_hz_apply {
            let _ = display::set_refresh_rate(saved_hz);
        }
        // Re-apply once after Hyprland finishes applying initial monitor rules on login
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1800));
            if let Ok(info) = display::get_display_info() {
                if info.current_hz != saved_hz && info.available_hz.contains(&saved_hz) {
                    let _ = display::set_refresh_rate(saved_hz);
                }
            }
        });
    }

    // Restore saved 0W dGPU Eco state on boot (uses passwordless `/usr/local/bin/blade-ctl-gpu` if installed)
    if boot_app.config.dgpu_eco_off && !gpu::get_dgpu_state().is_disabled() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(1200));
            let _ = gpu::set_dgpu_enabled(false);
        });
    }

    boot_app.apply_power_and_fans();
    boot_app.apply_lighting();
    boot_app.apply_fn_primary_mode();
    boot_app.save_config();

    let _ = set_windows_startup(boot_app.config.apply_on_startup);
    if let Ok(mut sc) = shared_config.lock() {
        sc.0 = boot_app.config.clone();
        sc.1 = false;
    }
    if let Ok(mut rpms) = live_rpms.lock() {
        *rpms = (boot_app.fan1_live_rpm, boot_app.fan2_live_rpm);
    }
    let init_status = Arc::new(Mutex::new((
        boot_app.firmware,
        boot_app.device_mode,
        boot_app.status_msg.clone(),
        boot_app.status_is_err,
    )));

    osd::start();

    let bg_device = Arc::clone(&device);
    let bg_snap = Arc::clone(&lighting_snapshot);
    let bg_cfg = Arc::clone(&shared_config);
    let bg_rpms = Arc::clone(&live_rpms);
    let _ = effects_io::now_secs();
    let mut bg_fn_listener = fn_listener;
    std::thread::spawn(move || {
        let mut high_res_timer_on = false;
        let mut last_applied_snap_ver = bg_snap.lock().map(|s| s.version).unwrap_or(0);
        let mut last_hw_watch = Instant::now();
        let mut last_rpm_poll = Instant::now() - Duration::from_secs(5);
        let mut last_hw_brightness_poll = Instant::now() - Duration::from_secs(5);
        let mut prev_fn_held = false;
        let mut last_reconnect_try = Instant::now() - Duration::from_secs(5);
        let mut last_touchpad_enabled = osd::is_precision_touchpad_enabled();
        let mut last_on_battery = is_on_battery_power();
        let mut last_resume_epoch = power_monitor::resume_epoch();
        let mut last_power_epoch = power_monitor::power_status_epoch();
        let mut lighting_turned_off_for_display = false;
        let mut settled_resting_frame_sent = false;
        let mut recommit_deadlines: [Option<Instant>; 2] = [
            Some(Instant::now() + Duration::from_millis(850)),
            Some(Instant::now() + Duration::from_millis(2400)),
        ];

        loop {
            let seen_wake = power_monitor::engine_wake_gen();
            let tick_start = Instant::now();
            let mut force_hw_recommit = false;
            let mut force_power_recommit = false;
            let mut notify_ui = false;

            // 1) Handle Tray right-click actions 24/7
            let modes: Vec<TrayAction> = tray_bg_modes
                .lock()
                .map(|mut q| q.drain(..).collect())
                .unwrap_or_default();
            for act in modes {
                match act {
                    TrayAction::SetBalanced => {
                        apply_power_mode_bg(&bg_device, &bg_cfg, PerformanceMode::Balanced);
                        notify_ui = true;
                    }
                    TrayAction::SetSilent => {
                        apply_power_mode_bg(&bg_device, &bg_cfg, PerformanceMode::Silent);
                        notify_ui = true;
                    }
                    TrayAction::SetCustom => {
                        apply_power_mode_bg(&bg_device, &bg_cfg, PerformanceMode::Custom);
                        notify_ui = true;
                    }
                    TrayAction::Quit => {
                        if let Ok(sc) = bg_cfg.lock() {
                            let _ = sc.0.save();
                        }
                        set_high_res_timer(&mut high_res_timer_on, false);
                        tray::shutdown_tray();
                        std::process::exit(0);
                    }
                }
            }

                // 2) Handle native Fn hotkeys 24/7 (<1ms wakeup via Condvar)
                for act in bg_fn_listener.poll() {
                    match act {
                        FnAction::CyclePerformanceMode => {
                            let on_batt = is_on_battery_power();
                            let next = bg_cfg
                                .lock()
                                .map(|sc| sc.0.performance_mode.next_cycle(on_batt))
                                .unwrap_or(PerformanceMode::Balanced);
                            apply_power_mode_bg(&bg_device, &bg_cfg, next);
                            notify_ui = true;
                        }
                        FnAction::CycleRefreshRate => {
                            if let Ok(info) = display::get_display_info() {
                                if info.available_hz.len() >= 2 {
                                    let idx = info
                                        .available_hz
                                        .iter()
                                        .position(|&h| h == info.current_hz)
                                        .unwrap_or(0);
                                    let next_hz =
                                        info.available_hz[(idx + 1) % info.available_hz.len()];
                                    if display::set_refresh_rate(next_hz).is_ok() {
                                        osd::show("Refresh Rate", format!("{next_hz} Hz"));
                                        if let Ok(mut sc) = bg_cfg.lock() {
                                            sc.0.refresh_rate_hz = Some(next_hz);
                                            sc.1 = true;
                                            let _ = sc.0.save();
                                        }
                                        notify_ui = true;
                                    }
                                }
                            }
                        }
                        FnAction::ToggleTouchpad => {
                            fn_keys::trigger_touchpad_toggle();
                            std::thread::sleep(Duration::from_millis(90));
                            let now_tp = osd::is_precision_touchpad_enabled();
                            last_touchpad_enabled = now_tp;
                            let label = match now_tp {
                                Some(true) => "Enabled",
                                Some(false) => "Disabled",
                                None => "Toggled",
                            };
                            osd::show("Touchpad", label);
                        }
                        FnAction::HardwareBrightnessChanged(val) => {
                            if !lighting_turned_off_for_display && power_monitor::is_display_on() {
                                let mut prev_b = val;
                                if let Ok(mut sc) = bg_cfg.lock() {
                                    prev_b = sc.0.brightness;
                                    sc.0.brightness = val;
                                    sc.1 = true;
                                    let _ = sc.0.save();
                                }
                                if let Ok(mut s) = bg_snap.lock() {
                                    s.brightness = val;
                                    // Do NOT send 0x03 0x0A back to the keyboard while Fn is physically held!
                                    // The Razer firmware already applied `val` itself; only schedule a deferred
                                    // frame push if waking from 0% into a software/animated effect.
                                    if prev_b == 0 && val > 0 && is_animated_lighting_effect(s.effect) {
                                        s.version = s.version.wrapping_add(1);
                                    }
                                }
                                notify_ui = true;
                                let pct = ((val as f32 / 255.0) * 100.0).round() as u8;
                                osd::show("Keyboard Backlight", format!("{pct}%"));
                            }
                        }
                        FnAction::StepKeyboardBrightness(delta) => {
                            let next = if let Ok(mut sc) = bg_cfg.lock() {
                                let cur = sc.0.brightness as i16;
                                let next = (cur + delta).clamp(0, 255) as u8;
                                sc.0.brightness = next;
                                sc.1 = true;
                                let _ = sc.0.save();
                                Some(next)
                            } else {
                                None
                            };
                            if let Some(next) = next {
                                if let Ok(mut s) = bg_snap.lock() {
                                    s.brightness = next;
                                    s.version = s.version.wrapping_add(1);
                                }
                                force_hw_recommit = true;
                                notify_ui = true;
                                let pct = ((next as f32 / 255.0) * 100.0).round() as u8;
                                osd::show("Keyboard Backlight", format!("{pct}%"));
                            }
                        }
                        FnAction::StepScreenBrightness(delta) => {
                            step_windows_screen_brightness(delta);
                        }
                    }
                }

                // 3) System Resume from Sleep / Modern Standby / Hibernate / Windows 11 Fast Startup
                let cur_resume = power_monitor::resume_epoch();
                if cur_resume != last_resume_epoch {
                    last_resume_epoch = cur_resume;
                    // Force fresh USB HID handle after Sleep / Hibernate / Fast Startup
                    if let Ok(mut guard) = bg_device.lock() {
                        *guard = None;
                    }
                    last_reconnect_try = Instant::now() - Duration::from_secs(5);
                    force_power_recommit = true;
                    force_hw_recommit = true;
                    recommit_deadlines = [
                        Some(Instant::now() + Duration::from_millis(850)),
                        Some(Instant::now() + Duration::from_millis(2500)),
                    ];
                }

                // 4) Instant AC <-> Battery hot-plug detection (plus delayed EC override at +750ms & +1900ms!)
                let cur_power_ep = power_monitor::power_status_epoch();
                let cur_batt = is_on_battery_power();
                if cur_batt != last_on_battery || cur_power_ep != last_power_epoch {
                    let source_flipped = cur_batt != last_on_battery;
                    last_on_battery = cur_batt;
                    last_power_epoch = cur_power_ep;
                    force_power_recommit = true;
                    force_hw_recommit = true;
                    recommit_deadlines = [
                        Some(Instant::now() + Duration::from_millis(750)),
                        Some(Instant::now() + Duration::from_millis(1900)),
                    ];
                    if source_flipped {
                        if let Ok(mut sc) = bg_cfg.lock() {
                            sc.1 = true;
                        }
                        notify_ui = true;
                        osd::show(
                            "Power Source",
                            if cur_batt {
                                "Battery (DC)"
                            } else {
                                "AC Adapter Plugged"
                            },
                        );
                    }
                }

                // 5) Check scheduled delayed hardware re-commits (overrides Razer EC's delayed AC/DC & boot resets)
                let now_check = Instant::now();
                for slot in &mut recommit_deadlines {
                    if let Some(dl) = *slot {
                        if now_check >= dl {
                            *slot = None;
                            force_power_recommit = true;
                            force_hw_recommit = true;
                        }
                    }
                }

                // 6) Lightweight touchpad status check (every 2.5s while display is on)
                if power_monitor::is_display_on()
                    && last_hw_watch.elapsed() >= Duration::from_millis(2500)
                {
                    last_hw_watch = Instant::now();
                    let cur_tp = osd::is_precision_touchpad_enabled();
                    if let (Some(prev), Some(now_tp)) = (last_touchpad_enabled, cur_tp) {
                        if prev != now_tp {
                            osd::show("Touchpad", if now_tp { "Enabled" } else { "Disabled" });
                        }
                    }
                    last_touchpad_enabled = cur_tp;
                }

                // 7) Auto-reconnect Razer USB HID control interface if disconnected or invalidated by sleep
                let needs_open = bg_device.lock().map(|g| g.is_none()).unwrap_or(false);
                if needs_open && last_reconnect_try.elapsed() >= Duration::from_secs(2) {
                    last_reconnect_try = Instant::now();
                    if reconnect_blade_device_bg(&bg_device) {
                        force_power_recommit = true;
                        force_hw_recommit = true;
                    }
                }

                if force_power_recommit {
                    reapply_power_silent_bg(&bg_device, &bg_cfg);
                }

                // 8) Smart Zero-Idle-CPU Lighting Engine
                let mut actively_streaming = false;
                let mut hid_io_failed = false;
                let snap = bg_snap.lock().ok().map(|s| s.clone());
                if let Some(s) = snap {
                    let display_on = power_monitor::is_display_on();
                    let blank_for_display = s.off_on_display_off && !display_on;
                    let visible_backlight = !blank_for_display
                        && s.effect != LightingEffect::Off
                        && s.brightness > 0;

                    let wants_keys = visible_backlight
                        && (matches!(s.effect, LightingEffect::Reactive | LightingEffect::Ripple)
                            || (s.effect == LightingEffect::ChromaStudio
                                && s.profile.uses_key_reactive_or_ripple()));
                    let wants_audio = visible_backlight && s.effect == LightingEffect::AudioMeter;
                    effects_io::set_key_effects_active(wants_keys);
                    effects_io::set_audio_meter_active(wants_audio);

                    if blank_for_display {
                        if !lighting_turned_off_for_display {
                            lighting_turned_off_for_display = true;
                            if let Ok(mut guard) = bg_device.lock() {
                                if let Some(dev) = guard.as_mut() {
                                    dev.reset_custom_frame_mode();
                                    let _ = dev.set_brightness(0);
                                    let _ = dev.set_hardware_matrix_effect(
                                        LightingEffect::Off,
                                        s.rgb_color1,
                                        s.rgb_color2,
                                        s.effect_speed,
                                    );
                                    let _ = dev.set_logo_mode(LogoMode::Off);
                                }
                            }
                        }
                    } else {
                        if lighting_turned_off_for_display {
                            lighting_turned_off_for_display = false;
                            force_hw_recommit = true;
                            reapply_power_silent_bg(&bg_device, &bg_cfg);
                            recommit_deadlines[0] =
                                Some(Instant::now() + Duration::from_millis(750));
                        }

                        let snap_changed = s.version != last_applied_snap_ver;
                        let need_apply = (snap_changed || force_hw_recommit) && !fn_keys::is_fn_held();
                        let active_logo = s.active_logo(cur_batt);

                        if s.effect == LightingEffect::Off {
                            // Explicitly selected `Effect: Off` -> hardware matrix Off (0x03 0x0A [0x00])
                            if need_apply {
                                if let Ok(mut guard) = bg_device.lock() {
                                    if let Some(dev) = guard.as_mut() {
                                        dev.reset_custom_frame_mode();
                                        if dev.set_brightness(0).is_err()
                                            || dev
                                                .set_hardware_matrix_effect(
                                                    LightingEffect::Off,
                                                    s.rgb_color1,
                                                    s.rgb_color2,
                                                    s.effect_speed,
                                                )
                                                .is_err()
                                            || dev.set_logo_mode(active_logo).is_err()
                                        {
                                            hid_io_failed = true;
                                        } else {
                                            last_applied_snap_ver = s.version;
                                        }
                                    }
                                }
                            }
                        } else if !is_animated_lighting_effect(s.effect) {
                            // Hardware Native Static (`0x03 0x0A [0x06, R, G, B]`):
                            // Always keep Static loaded in EC even when brightness == 0 so hardware Fn+F11
                            // immediately lights up the keyboard instead of staying stuck in Effect::Off!
                            if need_apply {
                                if let Ok(mut guard) = bg_device.lock() {
                                    if let Some(dev) = guard.as_mut() {
                                        dev.reset_custom_frame_mode();
                                        if dev
                                            .set_hardware_matrix_effect(
                                                LightingEffect::Static,
                                                s.rgb_color1,
                                                s.rgb_color2,
                                                s.effect_speed,
                                            )
                                            .is_err()
                                            || dev.set_brightness(s.brightness).is_err()
                                            || dev.set_logo_mode(active_logo).is_err()
                                        {
                                            hid_io_failed = true;
                                        } else {
                                            last_applied_snap_ver = s.version;
                                        }
                                    }
                                }
                            }
                        } else if s.brightness == 0 {
                            // Software / ChromaStudio effect at 0% brightness: set brightness=0 without
                            // clobbering the matrix with Effect::Off, and pause 25 FPS USB streaming!
                            if need_apply {
                                if let Ok(mut guard) = bg_device.lock() {
                                    if let Some(dev) = guard.as_mut() {
                                        if dev.set_brightness(0).is_err()
                                            || dev.set_logo_mode(active_logo).is_err()
                                        {
                                            hid_io_failed = true;
                                        } else {
                                            last_applied_snap_ver = s.version;
                                        }
                                    }
                                }
                            }
                        } else if s.effect == LightingEffect::ChromaStudio
                            && !s.profile.has_animated_layer()
                        {
                            // Static per-key Chroma Studio profile: push 80-key matrix ONCE when changed/woken (0 USB spam!)
                            if need_apply {
                                let frame = s.profile.render_matrix(effects_io::now_secs());
                                if let Ok(mut guard) = bg_device.lock() {
                                    if let Some(dev) = guard.as_mut() {
                                        dev.reset_custom_frame_mode();
                                        if dev.set_brightness(s.brightness).is_err()
                                            || dev.apply_chroma_matrix(&frame).is_err()
                                            || dev.set_logo_mode(active_logo).is_err()
                                        {
                                            hid_io_failed = true;
                                        } else {
                                            last_applied_snap_ver = s.version;
                                        }
                                    }
                                }
                            }
                        } else {
                            // Animated effects: check whether effect is demand-driven (Reactive / Ripple / AudioMeter)
                            let demand_driven = matches!(
                                s.effect,
                                LightingEffect::Reactive
                                    | LightingEffect::Ripple
                                    | LightingEffect::AudioMeter
                            ) || (s.effect == LightingEffect::ChromaStudio
                                && !s.profile.has_continuous_animation()
                                && s.profile.uses_key_reactive_or_ripple());

                            if need_apply {
                                settled_resting_frame_sent = false;
                                if let Ok(mut guard) = bg_device.lock() {
                                    if let Some(dev) = guard.as_mut() {
                                        dev.reset_custom_frame_mode();
                                        if dev.set_brightness(s.brightness).is_err()
                                            || dev.set_logo_mode(active_logo).is_err()
                                        {
                                            hid_io_failed = true;
                                        } else {
                                            last_applied_snap_ver = s.version;
                                        }
                                    }
                                }
                            }

                            let demand_active = if !demand_driven {
                                true
                            } else if s.effect == LightingEffect::AudioMeter {
                                let (lvl, hold) = effects_io::get_live_audio_levels();
                                lvl > 0.005 || hold > 0.01
                            } else {
                                effects_io::has_recent_key_activity(2400)
                            };

                            let should_push_frame = if demand_active {
                                actively_streaming = true;
                                settled_resting_frame_sent = false;
                                true
                            } else if !settled_resting_frame_sent {
                                actively_streaming = false;
                                true
                            } else {
                                actively_streaming = false;
                                false
                            };

                            if should_push_frame && !hid_io_failed {
                                let t = effects_io::now_secs();
                                let frame = if s.effect == LightingEffect::ChromaStudio {
                                    s.profile.render_matrix(t)
                                } else {
                                    render_quick_effect_matrix(
                                        s.effect,
                                        t,
                                        s.effect_speed,
                                        s.rgb_color1,
                                        s.rgb_color2,
                                    )
                                };
                                if let Ok(mut guard) = bg_device.lock() {
                                    if let Some(dev) = guard.as_mut() {
                                        if dev.apply_chroma_matrix(&frame).is_err() {
                                            hid_io_failed = true;
                                        } else if !demand_active {
                                            settled_resting_frame_sent = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if hid_io_failed {
                    if let Ok(mut guard) = bg_device.lock() {
                        *guard = None;
                    }
                }

                // Enable 1ms Windows kernel timer ONLY while actively streaming 25 FPS lighting!
                set_high_res_timer(&mut high_res_timer_on, actively_streaming);

                // 9) Poll live fan RPM & hardware keyboard brightness
                let ui_awake = tray::is_window_visible()
                    && power_monitor::is_display_on()
                    && power_monitor::is_session_unlocked();
                let fn_held_now = fn_keys::is_fn_held();
                let fn_just_released = prev_fn_held && !fn_held_now;
                prev_fn_held = fn_held_now;

                let should_poll_rpm =
                    ui_awake && last_rpm_poll.elapsed() >= Duration::from_millis(2500);
                let should_poll_hw_brightness = !lighting_turned_off_for_display
                    && power_monitor::is_display_on()
                    && (fn_just_released
                        || (fn_held_now
                            && last_hw_brightness_poll.elapsed() >= Duration::from_millis(120))
                        || should_poll_rpm);

                if should_poll_rpm || should_poll_hw_brightness {
                    if should_poll_rpm {
                        last_rpm_poll = Instant::now();
                    }
                    if should_poll_hw_brightness {
                        last_hw_brightness_poll = Instant::now();
                    }
                    let mut synced_hw_b: Option<u8> = None;
                    if let Ok(mut guard) = bg_device.lock() {
                        if let Some(dev) = guard.as_mut() {
                            if should_poll_rpm {
                                let f1 = dev.get_live_fan_rpm(1).ok();
                                let f2 = dev.get_live_fan_rpm(2).ok();
                                if let Ok(mut rpms) = bg_rpms.lock() {
                                    if *rpms != (f1, f2) {
                                        *rpms = (f1, f2);
                                        notify_ui = true;
                                    }
                                }
                            }
                            if should_poll_hw_brightness {
                                if let Ok(hw_b) = dev.get_brightness() {
                                    synced_hw_b = Some(hw_b);
                                }
                            }
                        }
                    }

                    if let Some(hw_b) = synced_hw_b {
                        let mut changed_from: Option<u8> = None;
                        if let Ok(mut sc) = bg_cfg.lock() {
                            if sc.0.brightness != hw_b {
                                changed_from = Some(sc.0.brightness);
                                sc.0.brightness = hw_b;
                                sc.1 = true;
                                let _ = sc.0.save();
                            }
                        }
                        if let Some(prev_b) = changed_from {
                            if let Ok(mut s) = bg_snap.lock() {
                                s.brightness = hw_b;
                                if prev_b == 0
                                    && hw_b > 0
                                    && is_animated_lighting_effect(s.effect)
                                {
                                    s.version = s.version.wrapping_add(1);
                                }
                            }
                            notify_ui = true;
                            let pct = ((hw_b as f32 / 255.0) * 100.0).round() as u8;
                            osd::show("Keyboard Backlight", format!("{pct}%"));
                        }
                    }
                }

                if notify_ui && ui_awake {
                    tray::request_ui_repaint_if_visible();
                }

                // 10) Adaptive Condvar wait: 40ms (25 FPS) ONLY during active animation;
                // 120ms ONLY while Fn is physically held down; deep 5s sleep in tray!
                let mut wait_dur = if actively_streaming {
                    Duration::from_millis(40).saturating_sub(tick_start.elapsed())
                } else if fn_held_now {
                    Duration::from_millis(120)
                } else if !power_monitor::is_display_on() {
                    Duration::from_secs(10)
                } else if ui_awake {
                    Duration::from_millis(2500)
                } else {
                    Duration::from_secs(5)
                };

                let now_after = Instant::now();
                for dl in recommit_deadlines.iter().flatten() {
                    let rem = dl.saturating_duration_since(now_after);
                    if rem < wait_dur {
                        wait_dur = rem;
                    }
                }

                power_monitor::wait_engine_since(seen_wake, wait_dur);
            }
        });

    SharedCore {
        device,
        lighting_snapshot,
        shared_config,
        live_rpms,
        init_status,
    }
}

impl BladeApp {
    fn from_core(cc: &eframe::CreationContext<'_>, core: SharedCore) -> Self {
        theme::install_dotfiles_fonts(&cc.egui_ctx);
        apply_ghelper_theme(&cc.egui_ctx);
        tray::set_active_egui_ctx(Some(cc.egui_ctx.clone()));

        let config = core
            .shared_config
            .lock()
            .map(|sc| sc.0.clone())
            .unwrap_or_else(|_| AppConfig::load());
        let (fan1_live_rpm, fan2_live_rpm) =
            core.live_rpms.lock().map(|r| *r).unwrap_or((None, None));
        let (firmware, device_mode, status_msg, status_is_err) = core
            .init_status
            .lock()
            .map(|s| s.clone())
            .unwrap_or((None, None, "Ready".to_string(), false));

        let mut key_selection = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for k in BLADE_15_KEYS {
            key_selection[k.dev_row][k.dev_col] = true;
        }

        Self {
            device: core.device,
            lighting_snapshot: core.lighting_snapshot,
            shared_config: core.shared_config,
            live_rpms: core.live_rpms,
            firmware,
            device_mode,
            on_battery: is_on_battery_power(),
            config,
            display_info: display::get_display_info().ok(),
            dgpu_state: gpu::get_dgpu_state(),
            dgpu_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            dgpu_result: Arc::new(Mutex::new(None)),
            fan1_live_rpm,
            fan2_live_rpm,
            show_fans_power_drawer: false,
            show_chroma_studio_drawer: false,
            show_fn_hotkeys_drawer: false,
            studio_tool: StudioTool::Select,
            brush_color: [68, 214, 44],
            key_selection,
            selected_layer_idx: 0,
            status_msg,
            status_is_err,
            last_telemetry_poll: Instant::now(),
            razer_conflict_detected: check_razer_processes_running(),
            needs_bottom_right_snap: true,
            focus_on_first_frame: true,
            osd_ready: true,
        }
    }

    fn set_ok(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_is_err = false;
    }

    fn set_err(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_is_err = true;
    }

    fn sync_lighting_snapshot(&self) {
        let p_idx = self
            .config
            .active_chroma_profile
            .min(self.config.chroma_profiles.len().saturating_sub(1));
        if let Ok(mut snap) = self.lighting_snapshot.lock() {
            snap.version = snap.version.wrapping_add(1);
            snap.effect = self.config.lighting_effect;
            snap.profile = self.config.chroma_profiles[p_idx].clone();
            snap.rgb_color1 = self.config.rgb_color1;
            snap.rgb_color2 = self.config.rgb_color2;
            snap.effect_speed = self.config.effect_speed;
            snap.brightness = self.config.brightness;
            snap.logo_mode_ac = self.config.logo_mode;
            snap.logo_mode_dc = self.config.logo_mode_battery;
            snap.two_mode_logo = self.config.two_mode_logo;
            snap.off_on_display_off = self.config.off_on_display_off;
        }
        power_monitor::wake_engine();
    }

    fn current_logo_mode(&self) -> LogoMode {
        self.config.logo_for_power(self.on_battery)
    }

    fn save_config(&self) {
        let _ = self.config.save();
        if let Ok(mut sc) = self.shared_config.lock() {
            sc.0 = self.config.clone();
        }
    }

    fn quit_cleanly(&mut self) -> ! {
        self.save_config();
        tray::shutdown_tray();
        std::process::exit(0);
    }

    fn connect_device(&mut self, seed_from_hw: bool) {
        self.on_battery = is_on_battery_power();
        self.razer_conflict_detected = check_razer_processes_running();
        match BladeDevice::open() {
            Ok(mut dev) => {
                self.firmware = dev.get_firmware_version().ok();
                if let Ok((m, _)) = dev.get_device_mode() {
                    self.device_mode = Some(m);
                    if m != 0x00 && !self.razer_conflict_detected {
                        if dev.set_device_mode(0x00, 0x00).is_ok() {
                            self.device_mode = Some(0x00);
                        }
                    }
                }
                if seed_from_hw {
                    if let Ok((mode, manual_fan)) = dev.get_power_mode() {
                        self.config.performance_mode = mode;
                        self.config.manual_fan = manual_fan;
                    }
                    if let Ok(cpu) = dev.get_boost(1) {
                        self.config.cpu_boost = cpu;
                    }
                    if let Ok(gpu) = dev.get_boost(2) {
                        self.config.gpu_boost = gpu;
                    }
                    if let Ok(max_fan) = dev.get_max_fan_speed_mode() {
                        self.config.max_fan_speed_mode = max_fan;
                    }
                    if let Ok(target_rpm) = dev.get_target_fan_rpm(1) {
                        if (3400..=5200).contains(&target_rpm) {
                            self.config.fan_rpm = target_rpm;
                        }
                    }
                    if let Ok(b) = dev.get_brightness() {
                        self.config.brightness = b;
                    }
                    if let Ok(logo) = dev.get_logo_mode() {
                        if self.on_battery && self.config.two_mode_logo {
                            self.config.logo_mode_battery = logo;
                        } else {
                            self.config.logo_mode = logo;
                        }
                    }
                }
                self.fan1_live_rpm = dev.get_live_fan_rpm(1).ok();
                self.fan2_live_rpm = dev.get_live_fan_rpm(2).ok();
                set_multimedia_primary_hook_state(self.config.fn_multimedia_primary);
                let info = dev.interface_info.clone();
                if let Ok(mut guard) = self.device.lock() {
                    *guard = Some(dev);
                }
                self.sync_lighting_snapshot();
                self.set_ok(format!("Connected: Razer Blade 15 ({info})"));
            }
            Err(e) => {
                if let Ok(mut guard) = self.device.lock() {
                    *guard = None;
                }
                self.set_err(format!("Hardware not connected: {e}"));
            }
        }
    }

    fn stop_conflicting_razer_processes(&mut self) {
        let _ = Command::new("systemctl")
            .args(["--user", "stop", "openrazer-daemon.service"])
            .output();
        let _ = Command::new("pkill")
            .args(["-f", "openrazer-daemon"])
            .output();
        std::thread::sleep(Duration::from_millis(250));
        self.razer_conflict_detected = check_razer_processes_running();
        if let Ok(mut guard) = self.device.lock() {
            if let Some(dev) = guard.as_mut() {
                let _ = dev.set_device_mode(0x00, 0x00);
                self.device_mode = dev.get_device_mode().ok().map(|(m, _)| m);
            }
        }
        self.apply_all_hardware();
        self.set_ok("openrazer-daemon зупинено • Normal Mode (0x00) активний");
    }

    fn apply_power_and_fans(&mut self) {
        self.on_battery = is_on_battery_power();
        let mode = if self.on_battery && self.config.performance_mode == PerformanceMode::Custom {
            PerformanceMode::Balanced
        } else {
            self.config.performance_mode
        };
        let manual_fan =
            !self.on_battery && mode != PerformanceMode::Custom && self.config.manual_fan;

        // Sync Windows 11 Power Mode overlay (Best Power Efficiency / Balanced / Best Performance)
        apply_windows_power_overlay(mode);

        let res: Result<(Option<u16>, Option<u16>), String> = (|| {
            let mut guard = self.device.lock().map_err(|_| "Lock error".to_string())?;
            let dev = guard
                .as_mut()
                .ok_or_else(|| "Device not connected".to_string())?;

            if mode != PerformanceMode::Custom {
                let _ = dev.set_max_fan_speed_mode(false);
            }

            dev.set_power_mode(mode, manual_fan)?;

            if !self.on_battery && mode == PerformanceMode::Custom {
                dev.set_boost(1, self.config.cpu_boost)?;
                dev.set_boost(2, self.config.gpu_boost)?;
                dev.set_max_fan_speed_mode(self.config.max_fan_speed_mode)?;
            } else if manual_fan {
                dev.set_fan_rpm(self.config.fan_rpm)?;
            }

            let f1 = dev.get_live_fan_rpm(1).ok();
            let f2 = dev.get_live_fan_rpm(2).ok();
            Ok((f1, f2))
        })();

        // Cancel any previous manual-fan kick-start thread
        let kick_gen = FAN_KICK_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);

        match res {
            Ok((f1, f2)) => {
                self.fan1_live_rpm = f1;
                self.fan2_live_rpm = f2;
                self.save_config();

                // Fast spin-up kick-start: when jumping up to a higher manual RPM from low speed,
                // briefly pulse max fan speed (5200 RPM) for 1.3s so the Razer EC ramps voltage immediately,
                // then settle onto the exact requested target RPM.
                let live_rpm = f1.unwrap_or(0).max(f2.unwrap_or(0));
                let target_rpm = self.config.fan_rpm;
                if manual_fan && target_rpm >= 3600 && live_rpm.saturating_add(400) < target_rpm {
                    let dev_arc = Arc::clone(&self.device);
                    std::thread::spawn(move || {
                        if let Ok(mut guard) = dev_arc.lock() {
                            if let Some(dev) = guard.as_mut() {
                                let _ = dev.set_max_fan_speed_mode(true);
                                let _ = dev.set_fan_rpm(5200);
                            }
                        }
                        for _ in 0..13 {
                            std::thread::sleep(Duration::from_millis(100));
                            if FAN_KICK_GEN.load(Ordering::SeqCst) != kick_gen {
                                return;
                            }
                        }
                        if FAN_KICK_GEN.load(Ordering::SeqCst) == kick_gen {
                            if let Ok(mut guard) = dev_arc.lock() {
                                if let Some(dev) = guard.as_mut() {
                                    let _ = dev.set_max_fan_speed_mode(false);
                                    let _ = dev.set_power_mode(mode, true);
                                    let _ = dev.set_fan_rpm(target_rpm);
                                }
                            }
                        }
                    });
                }

                let pwr_tag = if self.on_battery { "Battery DC" } else { "AC" };
                self.set_ok(format!("Mode: {} ({pwr_tag})", mode.label()));
                if self.osd_ready {
                    osd::show("Performance Mode", format!("{} ({pwr_tag})", mode.label()));
                }
            }
            Err(e) => {
                self.save_config();
                self.set_err(e);
            }
        }
    }

    fn apply_lighting(&mut self) {
        self.on_battery = is_on_battery_power();
        let elapsed = effects_io::now_secs();
        let profile_idx = self
            .config
            .active_chroma_profile
            .min(self.config.chroma_profiles.len().saturating_sub(1));
        let brightness = self.config.brightness;
        let logo_mode = self.current_logo_mode();
        let effect = self.config.lighting_effect;
        let c1 = self.config.rgb_color1;
        let c2 = self.config.rgb_color2;
        let spd = self.config.effect_speed;

        let res: Result<(), String> = (|| {
            let mut guard = self.device.lock().map_err(|_| "Lock error".to_string())?;
            let dev = guard
                .as_mut()
                .ok_or_else(|| "Device not connected".to_string())?;

            dev.reset_custom_frame_mode();
            if effect == LightingEffect::Off {
                dev.set_brightness(0)?;
                dev.set_hardware_matrix_effect(LightingEffect::Off, c1, c2, spd)?;
            } else if effect == LightingEffect::Static {
                // Keep hardware Static loaded even at brightness == 0 so Fn + F11 works natively!
                dev.set_hardware_matrix_effect(LightingEffect::Static, c1, c2, spd)?;
                dev.set_brightness(brightness)?;
            } else if brightness == 0 {
                dev.set_brightness(0)?;
            } else if effect == LightingEffect::ChromaStudio {
                let studio_matrix =
                    self.config.chroma_profiles[profile_idx].render_matrix(elapsed);
                dev.set_brightness(brightness)?;
                dev.apply_chroma_matrix(&studio_matrix)?;
            } else {
                let matrix = render_quick_effect_matrix(effect, elapsed, spd, c1, c2);
                dev.set_brightness(brightness)?;
                dev.apply_chroma_matrix(&matrix)?;
            }

            dev.set_logo_mode(logo_mode)?;
            Ok(())
        })();

        self.sync_lighting_snapshot();

        match res {
            Ok(()) => {
                self.save_config();
                self.set_ok(format!("Lighting: {}", effect.label()));
            }
            Err(e) => {
                self.save_config();
                self.set_err(e);
            }
        }
    }

    fn apply_fn_primary_mode(&mut self) {
        set_multimedia_primary_hook_state(self.config.fn_multimedia_primary);
        self.save_config();
        let label = if self.config.fn_multimedia_primary {
            "Multimedia Primary (No Fn)"
        } else {
            "Standard F1–F12 Primary"
        };
        self.set_ok(format!("Fn-Row: {label}"));
        if self.osd_ready {
            osd::show("Function Keys", label);
        }
    }

    fn apply_all_hardware(&mut self) {
        self.apply_power_and_fans();
        self.apply_lighting();
        self.apply_fn_primary_mode();
    }

    fn cycle_performance_mode(&mut self) {
        self.on_battery = is_on_battery_power();
        self.config.performance_mode = self.config.performance_mode.next_cycle(self.on_battery);
        self.apply_power_and_fans();
    }

    fn cycle_refresh_rate(&mut self) {
        if let Ok(info) = display::get_display_info() {
            if info.available_hz.len() >= 2 {
                let idx = info
                    .available_hz
                    .iter()
                    .position(|&h| h == info.current_hz)
                    .unwrap_or(0);
                let next_hz = info.available_hz[(idx + 1) % info.available_hz.len()];
                if display::set_refresh_rate(next_hz).is_ok() {
                    self.config.refresh_rate_hz = Some(next_hz);
                    self.save_config();
                    self.display_info = display::get_display_info().ok();
                    self.set_ok(format!("Fn + R → {next_hz} Hz"));
                    osd::show("Refresh Rate", format!("{next_hz} Hz"));
                }
            }
        }
    }

    fn close_to_tray(&self) -> ! {
        self.save_config();
        tray::set_active_egui_ctx(None);
        tray::set_window_visible(false);
        tray::set_window_open(false);
        if let Ok(mut guard) = self.device.lock() {
            *guard = None;
        }
        tray::shutdown_tray();
        tray::spawn_detached_self(true);
        std::process::exit(0);
    }

    fn sync_from_background(&mut self) {
        if let Ok(mut sc) = self.shared_config.lock() {
            if sc.1 {
                self.config = sc.0.clone();
                sc.1 = false;
                self.display_info = display::get_display_info().ok();
                self.on_battery = is_on_battery_power();
            }
        }
    }
}

impl eframe::App for BladeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Early exit if minimized to taskbar (`—`): zero UI work, zero request_repaint!
        let is_min = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        tray::set_window_visible(!is_min);
        if is_min {
            return;
        }

        // On Wayland/Hyprland, closing via Super+Q, `✕`, clicking outside the window, or switching workspace
        // cleanly hands off to a fresh `--minimized` background tray daemon (<1ms, zero frozen ghost window!).
        DGPU_BUSY_GLOBAL.store(self.dgpu_busy.load(Ordering::Relaxed), Ordering::Relaxed);
        let pointer_in = ctx.input(|i| i.pointer.hover_pos().is_some());
        POINTER_INSIDE_WINDOW.store(pointer_in, Ordering::Release);

        if ctx.input(|i| i.viewport().close_requested())
            || AUTO_HIDE_TRIGGERED.load(Ordering::Acquire)
        {
            self.close_to_tray();
        }

        self.sync_from_background();

        if self.needs_bottom_right_snap && snap_window_to_bottom_right(ctx) {
            self.needs_bottom_right_snap = false;
        }
        if self.focus_on_first_frame && !self.needs_bottom_right_snap {
            self.focus_on_first_frame = false;
            tray::show_window_native(WINDOW_TITLE);
        }

        if let Ok(rpms) = self.live_rpms.lock() {
            self.fan1_live_rpm = rpms.0;
            self.fan2_live_rpm = rpms.1;
        }
        let pending_dgpu = self.dgpu_result.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = pending_dgpu {
            match res {
                Ok(st) => {
                    self.dgpu_state = st;
                    self.config.dgpu_eco_off = st.is_disabled();
                    self.save_config();
                    self.set_ok(format!("dGPU: {}", st.label()));
                    osd::show("dGPU (RTX 4070)", st.label());
                }
                Err(e) => {
                    self.dgpu_state = gpu::get_dgpu_state();
                    self.set_err(e);
                }
            }
        }
        if self.last_telemetry_poll.elapsed() >= Duration::from_secs(2) {
            self.last_telemetry_poll = Instant::now();
            self.on_battery = is_on_battery_power();
            self.display_info = display::get_display_info().ok();
            self.dgpu_state = gpu::get_dgpu_state();
            theme::apply_dotfiles_theme(ctx);
        }

        let pal = theme::palette();

        // === SUBTLE BOTTOM STATUS BAR ===
        egui::TopBottomPanel::bottom("m3_status_footer")
            .frame(
                egui::Frame::none()
                    .fill(pal.background)
                    .inner_margin(egui::Margin {
                        left: 16.0,
                        right: 16.0,
                        top: 2.0,
                        bottom: 8.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let dot_col = if self.status_is_err {
                        pal.error
                    } else {
                        pal.outline
                    };
                    ui.label(
                        egui::RichText::new(format!("•  {}", self.status_msg))
                            .size(10.8)
                            .color(dot_col),
                    );
                });
            });

        // === QUICKSHELL / MATERIAL 3 EXPRESSIVE CONTROL CENTER ===
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.background)
                    .inner_margin(egui::Margin {
                        left: 14.0,
                        right: 14.0,
                        top: 12.0,
                        bottom: 4.0,
                    }),
            )
            .show(ctx, |ui| {
                // 1) Top Quickshell-style Header Row
                self.ui_m3_header(ui, &pal);
                ui.add_space(10.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // 2) 2x2 Quick Settings Tiles (Hz, dGPU 0W, Fn Row, Sleep LED)
                        self.ui_m3_quick_tiles(ui);
                        ui.add_space(10.0);

                        // 3) Performance & Cooling Card
                        self.ui_m3_performance_card(ui, &pal);
                        ui.add_space(10.0);

                        // 4) Chroma Lighting & Lid Logo Card
                        self.ui_m3_chroma_card(ui, &pal);

                        // 5) Optional Fn Hotkeys Guide Card
                        if self.show_fn_hotkeys_drawer {
                            ui.add_space(10.0);
                            self.ui_m3_fn_guide_card(ui, &pal);
                        }
                    });
            });
    }
}

fn short_effect_label(eff: LightingEffect) -> &'static str {
    match eff {
        LightingEffect::Off => "Off",
        LightingEffect::Static => "Static Color",
        LightingEffect::BreathingSingle => "Breathing (1 Color)",
        LightingEffect::BreathingDual => "Breathing (2 Colors)",
        LightingEffect::BreathingRandom => "Breathing (Random)",
        LightingEffect::Spectrum => "Spectrum Cycle",
        LightingEffect::WaveLeft => "Wave Left",
        LightingEffect::WaveRight => "Wave Right",
        LightingEffect::Reactive => "Reactive Key",
        LightingEffect::Ripple => "Ripple Wave",
        LightingEffect::StarlightSingle => "Starlight (1 Color)",
        LightingEffect::StarlightDual => "Starlight (2 Colors)",
        LightingEffect::StarlightRandom => "Starlight (Random)",
        LightingEffect::Fire => "Fire",
        LightingEffect::Wheel => "Color Wheel",
        LightingEffect::Tidal => "Tidal",
        LightingEffect::AudioMeter => "Audio Meter",
        LightingEffect::AmbientAwareness => "Ambient Screen",
        LightingEffect::ChromaStudio => "Chroma Studio",
    }
}

impl BladeApp {
    /// Quickshell-style top bar: title + power/FW pill on left, circular icon actions on right.
    fn ui_m3_header(&mut self, ui: &mut egui::Ui, pal: &theme::DotfilesPalette) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Blade 15")
                    .size(17.0)
                    .color(pal.on_surface),
            );

            let pwr_txt = if self.on_battery {
                "󰁹 Battery"
            } else {
                "󱐋 AC"
            };
            egui::Frame::none()
                .fill(pal.surface_high)
                .rounding(11.0)
                .inner_margin(egui::Margin::symmetric(9.0, 3.5))
                .show(ui, |ui| {
                    let badge = if let Some((maj, min)) = self.firmware {
                        format!("{pwr_txt}  •  v{maj}.{min:02}")
                    } else {
                        pwr_txt.to_string()
                    };
                    ui.label(
                        egui::RichText::new(badge)
                            .size(11.0)
                            .color(pal.on_surface_variant),
                    );
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if theme::m3_icon_circle(ui, "󰐥", false, "Quit Blade Control").clicked() {
                    self.quit_cleanly();
                }
                if theme::m3_icon_circle(ui, "󰑐", false, "Sync hardware").clicked() {
                    self.connect_device(false);
                    self.apply_all_hardware();
                }
                if theme::m3_icon_circle(
                    ui,
                    "󰔡",
                    self.config.apply_on_startup,
                    "Autostart on login",
                )
                .clicked()
                {
                    self.config.apply_on_startup = !self.config.apply_on_startup;
                    self.save_config();
                    match set_windows_startup(self.config.apply_on_startup) {
                        Ok(()) => {
                            let st = if self.config.apply_on_startup {
                                "Enabled"
                            } else {
                                "Disabled"
                            };
                            self.set_ok(format!("Autostart: {st}"));
                        }
                        Err(e) => self.set_err(format!("Autostart error: {e}")),
                    }
                }
                if theme::m3_icon_circle(
                    ui,
                    "󰘥",
                    self.show_fn_hotkeys_drawer,
                    "Fn hotkeys cheat-sheet",
                )
                .clicked()
                {
                    self.show_fn_hotkeys_drawer = !self.show_fn_hotkeys_drawer;
                }
            });
        });

        if self.razer_conflict_detected {
            ui.add_space(8.0);
            egui::Frame::none()
                .fill(pal.error_container)
                .rounding(14.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("⚠ openrazer-daemon conflict")
                                .size(12.0)
                                .color(pal.error),
                        );
                        if ui.small_button("Stop daemon").clicked() {
                            self.stop_conflicting_razer_processes();
                        }
                    });
                });
        }
    }

    /// 2x2 Quickshell Quick Settings Grid: Display Hz, RTX 4070 0W Eco, Fn-Row Mode, Sleep LED.
    fn ui_m3_quick_tiles(&mut self, ui: &mut egui::Ui) {
        let total_w = ui.available_width();
        let gap = 8.0_f32;
        let tile_w = (total_w - gap) * 0.5;

        // Row 1: Display Refresh Rate + dGPU 0W Toggle
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            // Tile 1: Internal Display Hz
            let (hz_title, hz_sub, hz_active, hz_enabled) = if let Some(ref info) = self.display_info
            {
                (
                    format!("{} Hz", info.current_hz),
                    format!("{}×{} • Fn+R", info.width, info.height),
                    info.current_hz > 60,
                    info.available_hz.len() >= 2,
                )
            } else {
                (
                    "External".to_string(),
                    "eDP panel off".to_string(),
                    false,
                    false,
                )
            };
            if theme::m3_quick_tile(
                ui,
                "󰍹",
                &hz_title,
                &hz_sub,
                hz_active,
                hz_enabled,
                tile_w,
            )
            .clicked()
            {
                self.cycle_refresh_rate();
            }

            // Tile 2: NVIDIA RTX 4070 0W Eco Toggle
            let busy = self.dgpu_busy.load(Ordering::Relaxed);
            let is_off = self.dgpu_state.is_disabled();
            let gpu_sub = if busy {
                "Switching..."
            } else {
                match self.dgpu_state {
                    gpu::DgpuState::Disabled => "0W Eco Off",
                    gpu::DgpuState::Suspended => "Hybrid • D3cold",
                    gpu::DgpuState::Active => "Hybrid • Active",
                }
            };
            if theme::m3_quick_tile(
                ui,
                "󰢮",
                "RTX 4070",
                gpu_sub,
                !is_off,
                !busy,
                tile_w,
            )
            .clicked()
            {
                self.trigger_dgpu_toggle(is_off);
            }
        });

        ui.add_space(gap);

        // Row 2: Fn-Row Mode + Screen-Off LED Blackout
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            // Tile 3: Fn-Row Primary Mode
            let media = self.config.fn_multimedia_primary;
            let (fn_title, fn_sub) = if media {
                ("Media Row", "No Fn needed")
            } else {
                ("F1–F12 Row", "Standard F-keys")
            };
            if theme::m3_quick_tile(ui, "󰌌", fn_title, fn_sub, media, true, tile_w).clicked() {
                self.config.fn_multimedia_primary = !self.config.fn_multimedia_primary;
                self.apply_fn_primary_mode();
            }

            // Tile 4: Screen-Off Auto Blackout
            let auto_off = self.config.off_on_display_off;
            let led_sub = if auto_off {
                "Off with screen"
            } else {
                "Always active"
            };
            if theme::m3_quick_tile(ui, "󰔄", "Sleep LED", led_sub, auto_off, true, tile_w)
                .clicked()
            {
                self.config.off_on_display_off = !self.config.off_on_display_off;
                self.sync_lighting_snapshot();
                self.save_config();
            }
        });
    }

    fn trigger_dgpu_toggle(&mut self, enable: bool) {
        if self.dgpu_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let busy = Arc::clone(&self.dgpu_busy);
        let out_slot = Arc::clone(&self.dgpu_result);
        std::thread::spawn(move || {
            let res = gpu::set_dgpu_enabled(enable);
            if let Ok(mut g) = out_slot.lock() {
                *g = Some(res);
            }
            busy.store(false, Ordering::SeqCst);
            tray::request_ui_repaint_if_visible();
        });
    }

    /// Performance Mode, Live Dual Fan Gauges, and Expandable Tune Controls.
    fn ui_m3_performance_card(&mut self, ui: &mut egui::Ui, pal: &theme::DotfilesPalette) {
        let effective_mode =
            if self.on_battery && self.config.performance_mode == PerformanceMode::Custom {
                PerformanceMode::Balanced
            } else {
                self.config.performance_mode
            };

        theme::m3_card(ui, |ui| {
            let mut changed = false;

            // Card Header
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("󰓅  Performance")
                        .size(13.5)
                        .color(pal.on_surface),
                );
                ui.label(
                    egui::RichText::new("Fn+P")
                        .size(10.8)
                        .color(pal.outline),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::m3_header_chip(ui, "󰒓  Tune", self.show_fans_power_drawer).clicked()
                    {
                        self.show_fans_power_drawer = !self.show_fans_power_drawer;
                    }
                });
            });

            ui.add_space(8.0);

            // Segmented Stadium Mode Selector
            let active_idx = match effective_mode {
                PerformanceMode::Silent => 0,
                PerformanceMode::Balanced => 1,
                PerformanceMode::Custom => 2,
            };
            let items = [
                ("Silent", true),
                ("Balanced", true),
                ("Custom", !self.on_battery),
            ];
            if let Some(idx) = theme::m3_segmented_bar(ui, "perf_mode", &items, active_idx, 36.0) {
                let picked = match idx {
                    0 => PerformanceMode::Silent,
                    1 => PerformanceMode::Balanced,
                    _ => PerformanceMode::Custom,
                };
                if picked != self.config.performance_mode {
                    self.config.performance_mode = picked;
                    if picked == PerformanceMode::Custom {
                        self.show_fans_power_drawer = true;
                    }
                    changed = true;
                }
            }

            ui.add_space(8.0);

            // Dual Live Fan Telemetry Gauges
            let w = ui.available_width();
            let gap = 8.0_f32;
            let gw = (w - gap) * 0.5;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                theme::m3_fan_gauge(ui, "CPU", self.fan1_live_rpm, gw);
                theme::m3_fan_gauge(ui, "GPU", self.fan2_live_rpm, gw);
            });

            // Expandable Tune Drawer (Boost / Manual Fan Speed)
            if self.show_fans_power_drawer {
                ui.add_space(10.0);
                if self.on_battery {
                    ui.label(
                        egui::RichText::new("On battery, EC manages fan curves automatically.")
                            .size(11.5)
                            .color(pal.on_surface_variant),
                    );
                } else if self.config.performance_mode == PerformanceMode::Custom {
                    ui.label(
                        egui::RichText::new("CPU Boost")
                            .size(11.2)
                            .color(pal.on_surface_variant),
                    );
                    ui.add_space(3.0);
                    let cpu_idx = self.config.cpu_boost as usize;
                    if let Some(i) = theme::m3_segmented_bar(
                        ui,
                        "cpu_boost",
                        &[("Low", true), ("Med", true), ("High", true), ("Boost", true)],
                        cpu_idx,
                        31.0,
                    ) {
                        self.config.cpu_boost = BoostLevel::from_byte(i as u8);
                        changed = true;
                    }

                    ui.add_space(7.0);
                    ui.label(
                        egui::RichText::new("GPU Boost")
                            .size(11.2)
                            .color(pal.on_surface_variant),
                    );
                    ui.add_space(3.0);
                    let gpu_idx = (self.config.gpu_boost as usize).min(2);
                    if let Some(i) = theme::m3_segmented_bar(
                        ui,
                        "gpu_boost",
                        &[("Low", true), ("Med", true), ("High", true)],
                        gpu_idx,
                        31.0,
                    ) {
                        self.config.gpu_boost = BoostLevel::from_byte(i as u8);
                        changed = true;
                    }

                    ui.add_space(7.0);
                    let fan_idx = if self.config.max_fan_speed_mode { 1 } else { 0 };
                    if let Some(i) = theme::m3_segmented_bar(
                        ui,
                        "custom_fan",
                        &[("Auto Curve", true), ("Max 5200 RPM", true)],
                        fan_idx,
                        31.0,
                    ) {
                        self.config.max_fan_speed_mode = i == 1;
                        changed = true;
                    }
                } else {
                    let fan_mode_idx = if self.config.manual_fan { 1 } else { 0 };
                    if let Some(i) = theme::m3_segmented_bar(
                        ui,
                        "manual_fan",
                        &[("Auto (EC)", true), ("Manual RPM", true)],
                        fan_mode_idx,
                        32.0,
                    ) {
                        self.config.manual_fan = i == 1;
                        changed = true;
                    }

                    if self.config.manual_fan {
                        ui.add_space(8.0);
                        let mut norm =
                            ((self.config.fan_rpm.clamp(3400, 5200) - 3400) as f32) / 1800.0;
                        let val_txt = format!("{} RPM", self.config.fan_rpm);
                        let (live_chg, released) = theme::m3_expressive_slider(
                            ui,
                            "m3_fan_rpm_slider",
                            "󰈐",
                            "Target",
                            &val_txt,
                            &mut norm,
                            34.0,
                        );
                        if live_chg {
                            let stepped =
                                (3400 + ((norm * 18.0).round() as u16) * 100).clamp(3400, 5200);
                            if stepped != self.config.fan_rpm {
                                self.config.fan_rpm = stepped;
                                changed = true;
                            }
                        }
                        if released {
                            changed = true;
                        }
                    }
                }
            }

            if changed {
                self.apply_power_and_fans();
            }
        });
    }

    /// Chroma Lighting, Material 3 Expressive Brightness Bar, Lid Logo & Expandable 80-Key Studio.
    fn ui_m3_chroma_card(&mut self, ui: &mut egui::Ui, pal: &theme::DotfilesPalette) {
        let b_val = self.config.brightness;
        let pct = ((b_val as f32 / 255.0) * 100.0).round() as u8;
        let is_studio = self.config.lighting_effect == LightingEffect::ChromaStudio;

        theme::m3_card(ui, |ui| {
            let mut changed = false;

            // Card Header
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("󰏘  Chroma")
                        .size(13.5)
                        .color(pal.on_surface),
                );
                ui.label(
                    egui::RichText::new("Fn+F10/11")
                        .size(10.8)
                        .color(pal.outline),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::m3_header_chip(ui, "󰌌  Studio", self.show_chroma_studio_drawer)
                        .clicked()
                    {
                        self.show_chroma_studio_drawer = !self.show_chroma_studio_drawer;
                        if self.show_chroma_studio_drawer && !is_studio {
                            self.config.lighting_effect = LightingEffect::ChromaStudio;
                            changed = true;
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Material 3 Expressive Thick Brightness Bar (Quickshell slider style!)
            let mut b_norm = b_val as f32 / 255.0;
            let pct_str = format!("{pct}%");
            let (b_live, b_released) = theme::m3_expressive_slider(
                ui,
                "m3_kbd_brightness",
                "󰃠",
                "Backlight",
                &pct_str,
                &mut b_norm,
                36.0,
            );
            if b_live {
                let next_b = (b_norm * 255.0).round().clamp(0.0, 255.0) as u8;
                if next_b != self.config.brightness {
                    self.config.brightness = next_b;
                    self.sync_lighting_snapshot();
                    if let Ok(mut sc) = self.shared_config.lock() {
                        sc.0.brightness = next_b;
                    }
                    if let Ok(mut guard) = self.device.lock() {
                        if let Some(dev) = guard.as_mut() {
                            let _ = dev.set_brightness(next_b);
                        }
                    }
                }
            }
            if b_released {
                changed = true;
            }

            ui.add_space(8.0);

            // Mode Switch: Quick Effects vs Chroma Studio
            let mode_idx = if is_studio { 1 } else { 0 };
            if let Some(i) = theme::m3_segmented_bar(
                ui,
                "chroma_mode",
                &[("Quick Effects", true), ("Chroma Studio", true)],
                mode_idx,
                31.0,
            ) {
                if i == 1 && !is_studio {
                    self.config.lighting_effect = LightingEffect::ChromaStudio;
                    changed = true;
                } else if i == 0 && is_studio {
                    self.config.lighting_effect = LightingEffect::Static;
                    self.show_chroma_studio_drawer = false;
                    changed = true;
                }
            }

            if !is_studio {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let avail = ui.available_width();
                    let needs_c1 = matches!(
                        self.config.lighting_effect,
                        LightingEffect::Static
                            | LightingEffect::BreathingSingle
                            | LightingEffect::BreathingDual
                            | LightingEffect::Reactive
                            | LightingEffect::Ripple
                            | LightingEffect::StarlightSingle
                            | LightingEffect::StarlightDual
                            | LightingEffect::Tidal
                    );
                    let needs_c2 = matches!(
                        self.config.lighting_effect,
                        LightingEffect::BreathingDual
                            | LightingEffect::StarlightDual
                            | LightingEffect::Tidal
                    );
                    let swatches_w = (if needs_c1 { 34.0 } else { 0.0 })
                        + (if needs_c2 { 34.0 } else { 0.0 });

                    egui::ComboBox::from_id_salt("m3_effect_combo")
                        .selected_text(short_effect_label(self.config.lighting_effect))
                        .width((avail - swatches_w - 8.0).max(160.0))
                        .show_ui(ui, |ui| {
                            for &eff in LightingEffect::QUICK_EFFECTS {
                                if eff == LightingEffect::ChromaStudio {
                                    continue;
                                }
                                if ui
                                    .selectable_value(
                                        &mut self.config.lighting_effect,
                                        eff,
                                        short_effect_label(eff),
                                    )
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });

                    if needs_c1
                        && ui
                            .color_edit_button_srgb(&mut self.config.rgb_color1)
                            .changed()
                    {
                        changed = true;
                    }
                    if needs_c2
                        && ui
                            .color_edit_button_srgb(&mut self.config.rgb_color2)
                            .changed()
                    {
                        changed = true;
                    }
                });

                let needs_speed = matches!(
                    self.config.lighting_effect,
                    LightingEffect::BreathingSingle
                        | LightingEffect::BreathingDual
                        | LightingEffect::BreathingRandom
                        | LightingEffect::Spectrum
                        | LightingEffect::WaveLeft
                        | LightingEffect::WaveRight
                        | LightingEffect::Reactive
                        | LightingEffect::Ripple
                        | LightingEffect::StarlightSingle
                        | LightingEffect::StarlightDual
                        | LightingEffect::StarlightRandom
                        | LightingEffect::Fire
                        | LightingEffect::Wheel
                        | LightingEffect::Tidal
                );
                if needs_speed {
                    ui.add_space(6.0);
                    let spd_idx = match self.config.effect_speed {
                        0 | 1 => 0,
                        2 => 1,
                        _ => 2,
                    };
                    if let Some(i) = theme::m3_segmented_bar(
                        ui,
                        "effect_speed",
                        &[("Slow", true), ("Medium", true), ("Fast", true)],
                        spd_idx,
                        28.0,
                    ) {
                        self.config.effect_speed = match i {
                            0 => 1,
                            1 => 2,
                            _ => 4,
                        };
                        changed = true;
                    }
                }
            }

            ui.add_space(8.0);

            // Compact Dual Lid Logo Controls (AC & Battery)
            self.config.two_mode_logo = true;
            let logo_idx = |m: LogoMode| match m {
                LogoMode::Off => 0,
                LogoMode::Static => 1,
                LogoMode::Breathing => 2,
            };
            let idx_to_logo = |i: usize| match i {
                0 => LogoMode::Off,
                1 => LogoMode::Static,
                _ => LogoMode::Breathing,
            };

            ui.horizontal(|ui| {
                let lbl = if !self.on_battery {
                    "Logo AC ●"
                } else {
                    "Logo AC"
                };
                ui.allocate_ui(egui::vec2(76.0, 28.0), |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(lbl).size(11.3).color(if !self.on_battery {
                                pal.on_surface
                            } else {
                                pal.outline
                            }),
                        );
                    });
                });
                if let Some(i) = theme::m3_segmented_bar(
                    ui,
                    "logo_ac",
                    &[("Off", true), ("Static", true), ("Breath", true)],
                    logo_idx(self.config.logo_mode),
                    28.0,
                ) {
                    self.config.logo_mode = idx_to_logo(i);
                    changed = true;
                }
            });

            ui.add_space(5.0);

            ui.horizontal(|ui| {
                let lbl = if self.on_battery {
                    "Logo Bat ●"
                } else {
                    "Logo Bat"
                };
                ui.allocate_ui(egui::vec2(76.0, 28.0), |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(lbl).size(11.3).color(if self.on_battery {
                                pal.on_surface
                            } else {
                                pal.outline
                            }),
                        );
                    });
                });
                if let Some(i) = theme::m3_segmented_bar(
                    ui,
                    "logo_bat",
                    &[("Off", true), ("Static", true), ("Breath", true)],
                    logo_idx(self.config.logo_mode_battery),
                    28.0,
                ) {
                    self.config.logo_mode_battery = idx_to_logo(i);
                    changed = true;
                }
            });

            if changed {
                self.apply_lighting();
            }

            if self.show_chroma_studio_drawer {
                ui.add_space(10.0);
                self.ui_chroma_studio_drawer(ui, pal.primary, pal.on_surface_variant);
            }
        });
    }

    /// Expandable Chroma Studio 80-key per-key RGB & multi-layer editor
    fn ui_chroma_studio_drawer(
        &mut self,
        ui: &mut egui::Ui,
        green: egui::Color32,
        muted: egui::Color32,
    ) {
        let p_idx = self
            .config
            .active_chroma_profile
            .min(self.config.chroma_profiles.len().saturating_sub(1));
        self.config.active_chroma_profile = p_idx;

        let mut apply_needed = false;
        let mut save_needed = false;

        let pal = theme::palette();
        egui::Frame::none()
            .fill(pal.surface)
            .rounding(14.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Profile:").size(11.5).color(muted));
                    let current_name = self.config.chroma_profiles[p_idx].name.clone();
                    egui::ComboBox::from_id_salt("chroma_profile_select")
                        .selected_text(current_name)
                        .width(135.0)
                        .show_ui(ui, |ui| {
                            for i in 0..self.config.chroma_profiles.len() {
                                let pname = self.config.chroma_profiles[i].name.clone();
                                if ui
                                    .selectable_value(
                                        &mut self.config.active_chroma_profile,
                                        i,
                                        pname,
                                    )
                                    .clicked()
                                {
                                    self.selected_layer_idx = 0;
                                    apply_needed = true;
                                }
                            }
                        });

                    if ui.small_button("+ New").clicked() {
                        let n = self.config.chroma_profiles.len() + 1;
                        let mut p = ChromaProfile::preset_razer_gamer();
                        p.name = format!("Custom {n}");
                        self.config.chroma_profiles.push(p);
                        self.config.active_chroma_profile = self.config.chroma_profiles.len() - 1;
                        self.selected_layer_idx = 0;
                        apply_needed = true;
                    }

                    ui.color_edit_button_srgb(&mut self.brush_color);
                });

                ui.add_space(4.0);
                let tool_idx = match self.studio_tool {
                    StudioTool::Select => 0,
                    StudioTool::Brush => 1,
                    StudioTool::Eyedropper => 2,
                    StudioTool::Eraser => 3,
                };
                if let Some(i) = theme::m3_segmented_bar(
                    ui,
                    "studio_tool",
                    &[
                        ("Select", true),
                        ("Brush", true),
                        ("Pipette", true),
                        ("Eraser", true),
                    ],
                    tool_idx,
                    28.0,
                ) {
                    self.studio_tool = match i {
                        0 => StudioTool::Select,
                        1 => StudioTool::Brush,
                        2 => StudioTool::Eyedropper,
                        _ => StudioTool::Eraser,
                    };
                }

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Fill").clicked() {
                        let c = self.brush_color;
                        let prof = &mut self.config.chroma_profiles[p_idx];
                        for r in 0..MATRIX_ROWS {
                            for col in 0..MATRIX_COLS {
                                if self.key_selection[r][col] {
                                    prof.custom_keys[r][col] = Some(c);
                                }
                            }
                        }
                        apply_needed = true;
                    }
                    if ui.small_button("Clear").clicked() {
                        self.config.chroma_profiles[p_idx].custom_keys =
                            [[None; MATRIX_COLS]; MATRIX_ROWS];
                        apply_needed = true;
                    }
                    if ui.small_button("All").clicked() {
                        self.key_selection = [[false; MATRIX_COLS]; MATRIX_ROWS];
                        for k in BLADE_15_KEYS {
                            self.key_selection[k.dev_row][k.dev_col] = true;
                        }
                    }
                    if ui.small_button("None").clicked() {
                        self.key_selection = [[false; MATRIX_COLS]; MATRIX_ROWS];
                    }
                    for (grp, lbl) in [
                        (KeyGroup::Wasd, "WASD"),
                        (KeyGroup::Arrow, "Arrows"),
                        (KeyGroup::Function, "F-Row"),
                        (KeyGroup::Number, "1–0"),
                        (KeyGroup::Modifier, "Mods"),
                    ] {
                        if ui.small_button(lbl).clicked() {
                            self.key_selection = [[false; MATRIX_COLS]; MATRIX_ROWS];
                            for k in BLADE_15_KEYS {
                                if k.group == grp {
                                    self.key_selection[k.dev_row][k.dev_col] = true;
                                }
                            }
                        }
                    }
                });

                ui.add_space(6.0);
                let elapsed = effects_io::now_secs();
                if self.config.chroma_profiles[p_idx].has_animated_layer() {
                    ui.ctx().request_repaint_after(Duration::from_millis(40));
                }
                let preview_matrix = self.config.chroma_profiles[p_idx].render_matrix(elapsed);
                let painted = draw_keyboard_canvas(
                    ui,
                    &preview_matrix,
                    &mut self.key_selection,
                    &mut self.config.chroma_profiles[p_idx],
                    self.studio_tool,
                    &mut self.brush_color,
                );
                if painted {
                    self.config.lighting_effect = LightingEffect::ChromaStudio;
                    apply_needed = true;
                }

                ui.add_space(6.0);
                let prof = &mut self.config.chroma_profiles[p_idx];
                if self.selected_layer_idx >= prof.layers.len() {
                    self.selected_layer_idx = prof.layers.len().saturating_sub(1);
                }

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Layers").size(12.0).color(green));
                    if ui.small_button("+ Add Layer").clicked() {
                        let n = prof.layers.len() + 1;
                        let mut mask = self.key_selection;
                        if !mask.iter().flatten().any(|&b| b) {
                            for k in BLADE_15_KEYS {
                                mask[k.dev_row][k.dev_col] = true;
                            }
                        }
                        prof.layers.push(ChromaLayer {
                            name: format!("Layer {n}"),
                            enabled: true,
                            effect: LayerEffectType::Static,
                            color1: self.brush_color,
                            color2: [0, 200, 255],
                            speed: 1.5,
                            mask,
                        });
                        self.selected_layer_idx = prof.layers.len() - 1;
                        apply_needed = true;
                    }
                });

                let mut delete_idx: Option<usize> = None;
                let mut swap_pair: Option<(usize, usize)> = None;
                let num_layers = prof.layers.len();

                for i in 0..num_layers {
                    let is_selected = self.selected_layer_idx == i;
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut prof.layers[i].enabled, "").changed() {
                            apply_needed = true;
                        }
                        let label_txt = format!(
                            "{}. {} [{}]",
                            i + 1,
                            prof.layers[i].name,
                            prof.layers[i].effect.label()
                        );
                        if ui.selectable_label(is_selected, label_txt).clicked() {
                            self.selected_layer_idx = i;
                        }
                        if i > 0 && ui.small_button("↑").clicked() {
                            swap_pair = Some((i, i - 1));
                        }
                        if i + 1 < num_layers && ui.small_button("↓").clicked() {
                            swap_pair = Some((i, i + 1));
                        }
                        if num_layers > 1 && ui.small_button("✕").clicked() {
                            delete_idx = Some(i);
                        }
                    });
                }

                if let Some((a, b)) = swap_pair {
                    prof.layers.swap(a, b);
                    self.selected_layer_idx = b;
                    apply_needed = true;
                }
                if let Some(del) = delete_idx {
                    prof.layers.remove(del);
                    if self.selected_layer_idx >= prof.layers.len() {
                        self.selected_layer_idx = prof.layers.len().saturating_sub(1);
                    }
                    apply_needed = true;
                }

                if let Some(layer) = prof.layers.get_mut(self.selected_layer_idx) {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(egui::TextEdit::singleline(&mut layer.name).desired_width(100.0))
                            .changed()
                        {
                            save_needed = true;
                        }
                        egui::ComboBox::from_id_salt("layer_effect_combo")
                            .selected_text(layer.effect.label())
                            .width(190.0)
                            .show_ui(ui, |ui| {
                                for &eff in LayerEffectType::ALL {
                                    if ui
                                        .selectable_value(&mut layer.effect, eff, eff.label())
                                        .clicked()
                                    {
                                        apply_needed = true;
                                    }
                                }
                            });

                        if !matches!(
                            layer.effect,
                            LayerEffectType::SpectrumMap
                                | LayerEffectType::AnimatedWave
                                | LayerEffectType::AnimatedWheel
                                | LayerEffectType::AnimatedFire
                        ) && ui.color_edit_button_srgb(&mut layer.color1).changed()
                        {
                            apply_needed = true;
                        }
                        if matches!(
                            layer.effect,
                            LayerEffectType::GradientHorizontal
                                | LayerEffectType::GradientVertical
                                | LayerEffectType::GradientDiagonal
                                | LayerEffectType::RadialGlow
                                | LayerEffectType::AnimatedBreathing
                                | LayerEffectType::AnimatedTidal
                        ) && ui.color_edit_button_srgb(&mut layer.color2).changed()
                        {
                            apply_needed = true;
                        }
                        if ui.small_button("Bind Keys").clicked() {
                            layer.mask = self.key_selection;
                            apply_needed = true;
                        }
                    });
                }
            });

        if apply_needed {
            self.config.lighting_effect = LightingEffect::ChromaStudio;
            self.apply_lighting();
        } else if save_needed {
            self.sync_lighting_snapshot();
            self.save_config();
        }
    }

    /// Expandable Fn Hotkeys Cheat-Sheet Card (toggled from header `?` circle).
    fn ui_m3_fn_guide_card(&mut self, ui: &mut egui::Ui, pal: &theme::DotfilesPalette) {
        theme::m3_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("󰘥  Native Fn Shortcuts")
                        .size(13.2)
                        .color(pal.on_surface),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Test Hz").clicked() {
                        self.cycle_refresh_rate();
                    }
                    if ui.small_button("Test Mode").clicked() {
                        self.cycle_performance_mode();
                    }
                });
            });
            ui.add_space(6.0);
            egui::Grid::new("m3_fn_grid")
                .striped(false)
                .min_col_width(88.0)
                .spacing([10.0, 5.0])
                .show(ui, |ui| {
                    for item in NATIVE_FN_COMBINATIONS {
                        ui.label(
                            egui::RichText::new(item.keys)
                                .size(11.3)
                                .color(pal.primary),
                        )
                        .on_hover_text(item.handler_note);
                        ui.label(
                            egui::RichText::new(item.action_ua)
                                .size(11.2)
                                .color(pal.on_surface_variant),
                        )
                        .on_hover_text(item.handler_note);
                        ui.end_row();
                    }
                });
        });
    }
}

/// Zero-subprocess `/proc` check for conflicting `openrazer-daemon` process.
fn check_razer_processes_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else { continue };
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(cmdline) = std::fs::read_to_string(entry.path().join("cmdline")) {
            if cmdline.contains("openrazer-daemon") {
                return true;
            }
        }
    }
    false
}

fn reconnect_blade_device_bg(device: &Arc<Mutex<Option<BladeDevice>>>) -> bool {
    let conflict = check_razer_processes_running();
    match BladeDevice::open() {
        Ok(mut dev) => {
            if !conflict {
                if let Ok((m, _)) = dev.get_device_mode() {
                    if m != 0x00 {
                        let _ = dev.set_device_mode(0x00, 0x00);
                    }
                }
            }
            if let Ok(mut guard) = device.lock() {
                *guard = Some(dev);
            }
            true
        }
        Err(_) => false,
    }
}

fn apply_power_mode_bg(
    device: &Arc<Mutex<Option<BladeDevice>>>,
    shared_config: &Arc<Mutex<(AppConfig, bool)>>,
    requested: PerformanceMode,
) {
    let on_battery = is_on_battery_power();
    let mode = if on_battery && requested == PerformanceMode::Custom {
        PerformanceMode::Balanced
    } else {
        requested
    };

    let (cpu_boost, gpu_boost, max_fan_speed_mode, manual_fan, fan_rpm) =
        if let Ok(mut sc) = shared_config.lock() {
            sc.0.performance_mode = mode;
            sc.1 = true;
            let _ = sc.0.save();
            (
                sc.0.cpu_boost,
                sc.0.gpu_boost,
                sc.0.max_fan_speed_mode,
                !on_battery && mode != PerformanceMode::Custom && sc.0.manual_fan,
                sc.0.fan_rpm,
            )
        } else {
            return;
        };

    apply_windows_power_overlay(mode);

    if let Ok(mut guard) = device.lock() {
        if let Some(dev) = guard.as_mut() {
            if mode != PerformanceMode::Custom {
                let _ = dev.set_max_fan_speed_mode(false);
            }
            let _ = dev.set_power_mode(mode, manual_fan);
            if !on_battery && mode == PerformanceMode::Custom {
                let _ = dev.set_boost(1, cpu_boost);
                let _ = dev.set_boost(2, gpu_boost);
                let _ = dev.set_max_fan_speed_mode(max_fan_speed_mode);
            } else if manual_fan {
                let _ = dev.set_fan_rpm(fan_rpm);
            }
        }
    }

    let pwr_tag = if on_battery { "Battery DC" } else { "AC" };
    osd::show("Performance Mode", format!("{} ({pwr_tag})", mode.label()));
}

/// Silently re-commits saved power/boost/fan settings to the EC & Windows Power Overlay
/// (used on Sleep/Modern Standby wake and AC/DC hot-plug without showing a duplicate OSD).
fn reapply_power_silent_bg(
    device: &Arc<Mutex<Option<BladeDevice>>>,
    shared_config: &Arc<Mutex<(AppConfig, bool)>>,
) {
    let on_battery = is_on_battery_power();
    let (mode, cpu_boost, gpu_boost, max_fan_speed_mode, manual_fan, fan_rpm) =
        if let Ok(sc) = shared_config.lock() {
            let eff_mode = if on_battery && sc.0.performance_mode == PerformanceMode::Custom {
                PerformanceMode::Balanced
            } else {
                sc.0.performance_mode
            };
            (
                eff_mode,
                sc.0.cpu_boost,
                sc.0.gpu_boost,
                sc.0.max_fan_speed_mode,
                !on_battery && eff_mode != PerformanceMode::Custom && sc.0.manual_fan,
                sc.0.fan_rpm,
            )
        } else {
            return;
        };

    apply_windows_power_overlay(mode);

    if let Ok(mut guard) = device.lock() {
        if let Some(dev) = guard.as_mut() {
            if mode != PerformanceMode::Custom {
                let _ = dev.set_max_fan_speed_mode(false);
            }
            let _ = dev.set_power_mode(mode, manual_fan);
            if !on_battery && mode == PerformanceMode::Custom {
                let _ = dev.set_boost(1, cpu_boost);
                let _ = dev.set_boost(2, gpu_boost);
                let _ = dev.set_max_fan_speed_mode(max_fan_speed_mode);
            } else if manual_fan {
                let _ = dev.set_fan_rpm(fan_rpm);
            }
        }
    }
}

/// Linux kernels already provide sub-millisecond hrtimers; no global timer period boost needed.
fn set_high_res_timer(currently_on: &mut bool, want_on: bool) {
    *currently_on = want_on;
}

/// Syncs the Razer performance mode with `power-profiles-daemon` (`powerprofilesctl`).
fn apply_windows_power_overlay(mode: PerformanceMode) {
    let profile = match mode {
        PerformanceMode::Silent => "power-saver",
        PerformanceMode::Balanced => "balanced",
        PerformanceMode::Custom => "performance",
    };
    let _ = Command::new("powerprofilesctl")
        .args(["set", profile])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Adjusts laptop panel brightness via `brightnessctl` and shows an OSD notification.
fn step_windows_screen_brightness(delta: i16) {
    let step = delta.unsigned_abs();
    let arg = if delta >= 0 {
        format!("{step}%+")
    } else {
        format!("{step}%-")
    };
    let ok = Command::new("brightnessctl")
        .args(["set", &arg])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if ok {
        if let Ok(out) = Command::new("brightnessctl").args(["-m"]).output() {
            let line = String::from_utf8_lossy(&out.stdout);
            if let Some(pct) = line.split(',').nth(3) {
                osd::show("Screen Brightness", pct.trim());
                return;
            }
        }
        osd::show("Screen Brightness", arg);
    }
}

fn apply_ghelper_theme(ctx: &egui::Context) {
    theme::apply_dotfiles_theme(ctx);
}

fn snap_window_to_bottom_right(_ctx: &egui::Context) -> bool {
    true
}

/// Manages XDG autostart desktop entry (`~/.config/autostart/blade-ctl.desktop`).
fn set_windows_startup(enabled: bool) -> Result<(), String> {
    let home = std::env::var_os("HOME").ok_or("HOME not set")?;
    let dir = std::path::PathBuf::from(home).join(".config/autostart");
    let desktop_path = dir.join("blade-ctl.desktop");

    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("create_dir_all: {e}"))?;
        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Blade Control\n\
             Comment=Razer Blade 15 Hardware & Chroma Controller\n\
             Exec=\"{}\" --minimized\n\
             Terminal=false\n\
             Categories=Utility;HardwareSettings;\n\
             X-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&desktop_path, content).map_err(|e| format!("write desktop file: {e}"))?;
    } else if desktop_path.exists() {
        std::fs::remove_file(&desktop_path).map_err(|e| format!("remove desktop file: {e}"))?;
    }
    Ok(())
}

/// Ensures only ONE `blade-ctl` instance can run at a time using an exclusive `flock` on `$XDG_RUNTIME_DIR/blade-ctl.lock`.
fn acquire_single_instance_mutex() -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;

    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let lock_path = dir.join("blade-ctl.lock");

    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(lock_path)
        .ok()?;

    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        Some(file)
    } else {
        None
    }
}

fn main() -> eframe::Result<()> {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    // Acquire single-instance flock. If another instance is running:
    // - If we're launching the GUI and the existing instance is a `--minimized` daemon, ask it to hand over
    //   and wait briefly until it releases the lock.
    // - If the existing instance is already showing the GUI, focus it and exit.
    let _instance_guard = match acquire_single_instance_mutex() {
        Some(guard) => guard,
        None => {
            if start_minimized {
                // Handover from closing GUI: wait briefly for GUI process to exit and release flock.
                let mut acquired = None;
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(25));
                    if let Some(g) = acquire_single_instance_mutex() {
                        acquired = Some(g);
                        break;
                    }
                }
                match acquired {
                    Some(g) => g,
                    None => return Ok(()),
                }
            } else if tray::request_handover_from_existing() {
                let mut acquired = None;
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(25));
                    if let Some(g) = acquire_single_instance_mutex() {
                        acquired = Some(g);
                        break;
                    }
                }
                match acquired {
                    Some(g) => g,
                    None => return Ok(()),
                }
            } else {
                if !start_minimized {
                    tray::show_window_native(WINDOW_TITLE);
                }
                return Ok(());
            }
        }
    };

    tray::set_daemon_mode(start_minimized);
    tray::start_ipc_listener(WINDOW_TITLE);
    let core = init_core_engine();

    if start_minimized {
        // Pure headless tray + Fn hotkeys + Chroma daemon (0.000% idle CPU, zero OpenGL/Wayland surface!).
        tray::wait_until_daemon_exit();
        if let Ok(mut guard) = core.device.lock() {
            *guard = None;
        }
        tray::shutdown_tray();
        return Ok(());
    }

    let (icon_rgba, icon_w, icon_h) = tray::generate_icon_rgba();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([420.0, 880.0])
        .with_min_inner_size([380.0, 420.0])
        .with_app_id("blade-ctl")
        .with_title(WINDOW_TITLE)
        .with_icon(Arc::new(egui::IconData {
            rgba: icon_rgba,
            width: icon_w,
            height: icon_h,
        }));

    let options = eframe::NativeOptions {
        viewport,
        persist_window: false,
        ..Default::default()
    };

    tray::set_window_open(true);
    tray::set_window_visible(true);
    start_auto_hide_watchers();
    power_monitor::wake_engine();

    let res = eframe::run_native(
        "Blade Control",
        options,
        Box::new(move |cc| Ok(Box::new(BladeApp::from_core(cc, core)))),
    );

    tray::set_active_egui_ctx(None);
    tray::set_window_visible(false);
    tray::set_window_open(false);
    tray::shutdown_tray();
    res
}
