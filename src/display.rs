use serde::Deserialize;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct DisplayInfo {
    pub current_hz: u32,
    pub available_hz: Vec<u32>,
    pub width: u32,
    pub height: u32,
    pub output_name: String,
    pub pos_x: i32,
    pub pos_y: i32,
    pub scale: f32,
}

#[derive(Debug, Deserialize)]
struct HyprMonitor {
    name: String,
    width: u32,
    height: u32,
    #[serde(rename = "refreshRate")]
    refresh_rate: f64,
    x: i32,
    y: i32,
    scale: f32,
    #[serde(default)]
    disabled: bool,
    #[serde(rename = "availableModes", default)]
    available_modes: Vec<String>,
}

fn is_internal_panel(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("edp-") || lower.starts_with("lvds-") || lower.starts_with("dsi-")
}

/// Queries the built-in internal laptop panel (`eDP-*`) via `hyprctl monitors -j`.
/// External HDMI / DisplayPort / USB-C monitors are strictly ignored.
pub fn get_display_info() -> Result<DisplayInfo, String> {
    let out = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .map_err(|e| format!("Failed to run hyprctl: {e}"))?;

    if !out.status.success() {
        return Err(format!("hyprctl monitors failed with status {}", out.status));
    }

    let monitors: Vec<HyprMonitor> =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("Invalid hyprctl JSON: {e}"))?;

    let mon = monitors
        .into_iter()
        .find(|m| !m.disabled && is_internal_panel(&m.name))
        .ok_or_else(|| "Internal laptop display (eDP-*) is currently inactive".to_string())?;

    let current_hz = mon.refresh_rate.round() as u32;
    let prefix = format!("{}x{}@", mon.width, mon.height);

    let mut raw_rates = Vec::new();
    for mode_str in &mon.available_modes {
        if let Some(rest) = mode_str.strip_prefix(&prefix) {
            let hz_part = rest.trim_end_matches("Hz").trim();
            if let Ok(hz_f) = hz_part.parse::<f64>() {
                let hz = hz_f.round() as u32;
                if hz >= 48 && !raw_rates.contains(&hz) {
                    raw_rates.push(hz);
                }
            }
        }
    }

    if !raw_rates.contains(&current_hz) && current_hz >= 48 {
        raw_rates.push(current_hz);
    }
    raw_rates.sort_unstable();

    // Filter out fractional duplicates (e.g. 59 when 60 exists, 239 when 240 exists) unless currently active
    let available_hz: Vec<u32> = raw_rates
        .iter()
        .copied()
        .filter(|&hz| hz == current_hz || !raw_rates.contains(&(hz + 1)))
        .collect();

    Ok(DisplayInfo {
        current_hz,
        available_hz,
        width: mon.width,
        height: mon.height,
        output_name: mon.name,
        pos_x: mon.x,
        pos_y: mon.y,
        scale: mon.scale,
    })
}

/// Switches ONLY the internal laptop panel (`eDP-*`) refresh rate in Hyprland,
/// supporting both Hyprland 0.57+ Lua (`hyprctl eval`) and classic `hyprland.conf` (`hyprctl keyword`),
/// preserving its exact resolution, position, and scale.
pub fn set_refresh_rate(hz: u32) -> Result<(), String> {
    let info = get_display_info()?;
    let lua = format!(
        "hl.monitor({{ output = \"{}\", mode = \"{}x{}@{}\", position = \"{}x{}\", scale = {:.2} }})",
        info.output_name, info.width, info.height, hz, info.pos_x, info.pos_y, info.scale
    );

    if let Ok(out) = Command::new("hyprctl").args(["eval", &lua]).output() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if out.status.success() && stdout.trim() == "ok" {
            return Ok(());
        }
    }

    // Classic Hyprland fallback (`hyprctl keyword monitor ...`)
    let rule = format!(
        "{},{}x{}@{},{}x{},{:.2}",
        info.output_name, info.width, info.height, hz, info.pos_x, info.pos_y, info.scale
    );
    let out = Command::new("hyprctl")
        .args(["keyword", "monitor", &rule])
        .output()
        .map_err(|e| format!("Failed to run hyprctl: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && stdout.trim() == "ok" {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "hyprctl monitor switch failed: {} {}",
            stdout.trim(),
            stderr.trim()
        ))
    }
}
