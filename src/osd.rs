use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static TOUCHPAD_ENABLED: AtomicBool = AtomicBool::new(true);
static TOUCHPAD_DEVICE_NAME: OnceLock<Option<String>> = OnceLock::new();

/// No-op on Linux — OSD notifications are rendered directly by the active Wayland
/// notification daemon (Quickshell `illogical-impulse` notificationPopup) in native Matugen style.
pub fn start() {
    let _ = touchpad_device_name();
}

/// Displays a replacing OSD notification via `notify-send` (`org.freedesktop.Notifications`),
/// which Quickshell `ii` renders in the user's live Material You / Matugen dotfiles theme.
pub fn show(title: impl Into<String>, value: impl Into<String>) {
    let t = title.into();
    let v = value.into();
    let icon = match t.as_str() {
        "Performance Mode" => "preferences-system-power",
        "Refresh Rate" => "video-display",
        "Touchpad" => "input-touchpad",
        "Keyboard Backlight" => "keyboard-brightness-symbolic",
        "Screen Brightness" => "display-brightness-symbolic",
        "Power Source" => "battery",
        _ => "computer",
    };

    let _ = Command::new("notify-send")
        .args([
            "-a",
            "Blade Control",
            "-u",
            "low",
            "-t",
            "1500",
            "-i",
            icon,
            "-h",
            "string:x-canonical-private-synchronous:blade-ctl-osd",
            &t,
            &v,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn detect_hyprland_touchpad_name() -> Option<String> {
    let out = Command::new("hyprctl")
        .args(["devices", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let mice = val.get("mice")?.as_array()?;
    for dev in mice {
        if let Some(name) = dev.get("name").and_then(|v| v.as_str()) {
            let lower = name.to_ascii_lowercase();
            if lower.contains("touchpad") || lower.contains("elan") || lower.contains("synaptics") {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn touchpad_device_name() -> Option<&'static str> {
    TOUCHPAD_DEVICE_NAME
        .get_or_init(detect_hyprland_touchpad_name)
        .as_deref()
}

/// Returns the tracked enabled state of the laptop touchpad in Hyprland.
pub fn is_precision_touchpad_enabled() -> Option<bool> {
    touchpad_device_name()?;
    Some(TOUCHPAD_ENABLED.load(Ordering::Relaxed))
}

/// Toggles the laptop touchpad in Hyprland (supports both Hyprland 0.57+ Lua and classic `keyword`).
pub fn toggle_hyprland_touchpad() {
    let Some(name) = touchpad_device_name() else {
        return;
    };
    let prev = TOUCHPAD_ENABLED.load(Ordering::Relaxed);
    let next = !prev;
    let val = if next { "true" } else { "false" };

    let lua = format!("hl.device({{ name = \"{name}\", enabled = {val} }})");
    if let Ok(out) = Command::new("hyprctl")
        .args(["eval", &lua])
        .stdin(Stdio::null())
        .output()
    {
        if out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "ok" {
            TOUCHPAD_ENABLED.store(next, Ordering::Relaxed);
            return;
        }
    }

    let key = format!("device[{name}]:enabled");
    if let Ok(out) = Command::new("hyprctl")
        .args(["keyword", &key, val])
        .stdin(Stdio::null())
        .output()
    {
        if out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "ok" {
            TOUCHPAD_ENABLED.store(next, Ordering::Relaxed);
        }
    }
}
