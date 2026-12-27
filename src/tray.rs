use eframe::egui;
use ksni::menu::StandardItem;
use ksni::{Icon as KsniIcon, MenuItem, Tray, TrayService};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

static WINDOW_OPEN: AtomicBool = AtomicBool::new(false);
static WINDOW_VISIBLE: AtomicBool = AtomicBool::new(false);
static DAEMON_MODE: AtomicBool = AtomicBool::new(false);
static ACTIVE_EGUI_CTX: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();
static DAEMON_EXIT: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn ctx_slot() -> &'static Mutex<Option<egui::Context>> {
    ACTIVE_EGUI_CTX.get_or_init(|| Mutex::new(None))
}

fn daemon_exit_pair() -> &'static (Mutex<bool>, Condvar) {
    DAEMON_EXIT.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

pub fn set_daemon_mode(is_daemon: bool) {
    DAEMON_MODE.store(is_daemon, Ordering::Release);
}

pub fn set_active_egui_ctx(ctx: Option<egui::Context>) {
    if let Ok(mut slot) = ctx_slot().lock() {
        *slot = ctx;
    }
}

pub fn request_ui_repaint_if_visible() {
    if !is_window_open() || !is_window_visible() {
        return;
    }
    if let Ok(slot) = ctx_slot().lock() {
        if let Some(ref ctx) = *slot {
            ctx.request_repaint();
        }
    }
}

pub fn is_window_open() -> bool {
    WINDOW_OPEN.load(Ordering::Acquire)
}

pub fn set_window_open(open: bool) {
    WINDOW_OPEN.store(open, Ordering::Release);
}

pub fn is_window_visible() -> bool {
    WINDOW_VISIBLE.load(Ordering::Acquire)
}

pub fn set_window_visible(visible: bool) {
    WINDOW_VISIBLE.store(visible, Ordering::Release);
}

pub fn ipc_socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("blade-ctl.sock")
}

/// Spawns a fresh detached GUI instance of `blade-ctl` (used when reopening from the `--minimized` tray daemon).
pub fn spawn_detached_self(minimized: bool) {
    if let Ok(exe) = std::env::current_exe() {
        let mut cmd = Command::new(exe);
        if minimized {
            cmd.arg("--minimized");
        }
        let _ = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Starts the single-instance Unix socket listener:
/// - In `--minimized` daemon mode: `"handover"` replies `"daemon_exiting"` and exits cleanly so the GUI can take over.
/// - In GUI mode: `"handover"` / `"show"` replies `"gui_focused"` and focuses the existing window in Hyprland.
pub fn start_ipc_listener(window_title: &'static str) {
    let sock_path = ipc_socket_path();
    let _ = std::fs::remove_file(&sock_path);
    if let Ok(listener) = UnixListener::bind(&sock_path) {
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let mut buf = [0u8; 32];
                let n = s.read(&mut buf).unwrap_or(0);
                let msg = std::str::from_utf8(&buf[..n]).unwrap_or("").trim();
                if DAEMON_MODE.load(Ordering::Acquire) {
                    if msg == "handover" || msg == "show" {
                        let _ = s.write_all(b"daemon_exiting");
                        let _ = s.flush();
                        let (mtx, cvar) = daemon_exit_pair();
                        if let Ok(mut done) = mtx.lock() {
                            *done = true;
                            cvar.notify_all();
                        }
                        break;
                    }
                } else {
                    let _ = s.write_all(b"gui_focused");
                    let _ = s.flush();
                    open_or_focus_window(window_title);
                }
            }
        });
    }
}

/// Contacts an already-running instance over `$XDG_RUNTIME_DIR/blade-ctl.sock`.
/// Returns `true` if the existing instance was a `--minimized` daemon that is exiting to hand over to us,
/// or `false` if a GUI window is already open (and has now been focused).
pub fn request_handover_from_existing() -> bool {
    let Ok(mut stream) = UnixStream::connect(ipc_socket_path()) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(400)));
    let _ = stream.write_all(b"handover");
    let _ = stream.flush();
    let mut buf = [0u8; 32];
    let n = stream.read(&mut buf).unwrap_or(0);
    let reply = std::str::from_utf8(&buf[..n]).unwrap_or("").trim();
    reply == "daemon_exiting"
}

/// Parks the `--minimized` daemon main thread at 0.000% CPU until a GUI instance requests handover.
pub fn wait_until_daemon_exit() {
    let (mtx, cvar) = daemon_exit_pair();
    if let Ok(mut done) = mtx.lock() {
        while !*done {
            done = match cvar.wait(done) {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
        }
    }
}

/// Focuses the existing window in Hyprland by class.
pub fn show_window_native(_window_title: &str) {
    let _ = Command::new("hyprctl")
        .args([
            "eval",
            "hl.dispatch(hl.dsp.window.focus(\"class:^(blade-ctl)$\"))",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn shutdown_tray() {
    let _ = std::fs::remove_file(ipc_socket_path());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    SetBalanced,
    SetSilent,
    SetCustom,
    Quit,
}

fn toggle_or_open_window(window_title: &'static str, allow_close: bool) {
    if DAEMON_MODE.load(Ordering::Acquire) {
        // Spawn a fresh GUI instance; it will request handover and cleanly replace this daemon.
        spawn_detached_self(false);
    } else if is_window_open() {
        if allow_close {
            // Left-click on tray icon while window is open -> close cleanly back to tray!
            if let Ok(slot) = ctx_slot().lock() {
                if let Some(ref ctx) = *slot {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                    return;
                }
            }
            let _ = Command::new("hyprctl")
                .args([
                    "eval",
                    "hl.dispatch(hl.dsp.window.close(\"class:^(blade-ctl)$\"))",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        } else {
            set_window_visible(true);
            show_window_native(window_title);
            if let Ok(slot) = ctx_slot().lock() {
                if let Some(ref ctx) = *slot {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            }
            crate::power_monitor::wake_engine();
        }
    }
}

fn open_or_focus_window(window_title: &'static str) {
    toggle_or_open_window(window_title, false);
}

struct BladeTray {
    window_title: &'static str,
    actions: Arc<Mutex<Vec<TrayAction>>>,
    icon_argb: Vec<u8>,
}

impl BladeTray {
    fn push(&self, act: TrayAction) {
        if let Ok(mut q) = self.actions.lock() {
            q.push(act);
        }
        crate::power_monitor::wake_engine();
    }
}

impl Tray for BladeTray {
    fn id(&self) -> String {
        "blade-ctl".into()
    }

    fn title(&self) -> String {
        "Blade Control (Razer Blade 15)".into()
    }

    fn icon_pixmap(&self) -> Vec<KsniIcon> {
        vec![KsniIcon {
            width: 32,
            height: 32,
            data: self.icon_argb.clone(),
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        toggle_or_open_window(self.window_title, true);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Open Blade Control".into(),
                activate: Box::new(|this: &mut Self| open_or_focus_window(this.window_title)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Mode: Balanced".into(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::SetBalanced)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Mode: Silent".into(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::SetSilent)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Mode: Custom".into(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::SetCustom)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Spawns a pure-Rust D-Bus StatusNotifierItem (SNI) tray service (0.000% idle CPU,
/// natively supported by Quickshell `ii` / Waybar on Hyprland).
pub fn spawn_tray_thread(window_title: &'static str) -> Arc<Mutex<Vec<TrayAction>>> {
    let bg_mode_actions: Arc<Mutex<Vec<TrayAction>>> = Arc::new(Mutex::new(Vec::new()));
    let queue_for_tray = Arc::clone(&bg_mode_actions);

    let (rgba, _, _) = generate_icon_rgba();
    let mut icon_argb = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        icon_argb.push(px[3]);
        icon_argb.push(px[0]);
        icon_argb.push(px[1]);
        icon_argb.push(px[2]);
    }

    let tray = BladeTray {
        window_title,
        actions: queue_for_tray,
        icon_argb,
    };

    let service = TrayService::new(tray);
    service.spawn();

    bg_mode_actions
}

/// Generates the original classic 32x32 RGBA dark-background emerald-green circular 'B' icon.
pub fn generate_icon_rgba() -> (Vec<u8>, u32, u32) {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = ((y * SIZE + x) * 4) as usize;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= 14.5 {
                let mut r = 18u8;
                let mut g = 20u8;
                let mut b = 22u8;
                let a = 255u8;

                if (11.5..=14.0).contains(&dist) {
                    r = 68;
                    g = 214;
                    b = 44;
                }

                let bx = x as i32;
                let by = y as i32;
                let in_stem = (10..=12).contains(&bx) && (9..=22).contains(&by);
                let in_top_bar = (12..=19).contains(&bx) && (9..=11).contains(&by);
                let in_mid_bar = (12..=19).contains(&bx) && (15..=16).contains(&by);
                let in_bot_bar = (12..=20).contains(&bx) && (20..=22).contains(&by);
                let in_top_arc = (19..=21).contains(&bx) && (10..=15).contains(&by);
                let in_bot_arc = (20..=22).contains(&bx) && (16..=21).contains(&by);
                if in_stem
                    || in_top_bar
                    || in_mid_bar
                    || in_bot_bar
                    || in_top_arc
                    || in_bot_arc
                {
                    r = 68;
                    g = 214;
                    b = 44;
                }

                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = a;
            }
        }
    }

    (rgba, SIZE, SIZE)
}
