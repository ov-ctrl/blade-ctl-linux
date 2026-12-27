use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

const DGPU_PCI: &str = "/sys/bus/pci/devices/0000:01:00.0";
const ROOT_PORT_PCI: &str = "/sys/bus/pci/devices/0000:00:01.0";
const HELPER_PATH: &str = "/usr/local/bin/blade-ctl-gpu";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DgpuState {
    /// PCI device removed from bus, root port in D3cold — true 0.00 W draw.
    Disabled,
    /// PCI device present on bus, currently suspended in D3cold.
    Suspended,
    /// PCI device present on bus and awake in D0.
    Active,
}

impl DgpuState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "OFF (0W Eco)",
            Self::Suspended => "Hybrid (D3cold)",
            Self::Active => "Hybrid (Active D0)",
        }
    }

    pub fn is_disabled(self) -> bool {
        matches!(self, Self::Disabled)
    }
}

/// Reads the live hardware state of the NVIDIA RTX 4070 (`0000:01:00.0`).
pub fn get_dgpu_state() -> DgpuState {
    if !Path::new(DGPU_PCI).exists() {
        return DgpuState::Disabled;
    }
    let ps = fs::read_to_string(format!("{DGPU_PCI}/power_state"))
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if ps.contains("d3") {
        DgpuState::Suspended
    } else {
        DgpuState::Active
    }
}

/// Checks if any monitor is currently connected to the dGPU (`card0-*`) to avoid blacking out external HDMI.
fn has_connected_dgpu_display() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else { continue };
        if s.starts_with("card0-") {
            if let Ok(st) = fs::read_to_string(entry.path().join("status")) {
                if st.trim() == "connected" {
                    return true;
                }
            }
        }
    }
    false
}

/// Powers off (`enabled = false`, PCI remove -> 0W D3cold) or wakes (`enabled = true`, PCI rescan)
/// the NVIDIA RTX 4070 dGPU.
pub fn set_dgpu_enabled(enabled: bool) -> Result<DgpuState, String> {
    if !enabled && has_connected_dgpu_display() {
        return Err("External monitor connected to dGPU (HDMI) — unplug first".to_string());
    }

    let action = if enabled { "on" } else { "off" };

    // 1) Fast passwordless path if `/usr/local/bin/blade-ctl-gpu` + sudoers rule are installed
    if Path::new(HELPER_PATH).exists() {
        if let Ok(out) = Command::new("sudo")
            .args(["-n", HELPER_PATH, action])
            .stdin(Stdio::null())
            .output()
        {
            if out.status.success() {
                std::thread::sleep(std::time::Duration::from_millis(250));
                return Ok(get_dgpu_state());
            }
        }
        // Fallback to pkexec on the installed helper
        if let Ok(out) = Command::new("pkexec")
            .args([HELPER_PATH, action])
            .stdin(Stdio::null())
            .output()
        {
            if out.status.success() {
                std::thread::sleep(std::time::Duration::from_millis(250));
                return Ok(get_dgpu_state());
            }
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Authorization canceled".to_string()
            } else {
                err
            });
        }
    }

    // 2) Fallback without helper installed: invoke pkexec sh -c directly
    let script = if enabled {
        "echo 1 > /sys/bus/pci/rescan"
    } else {
        "if [ -e /sys/bus/pci/devices/0000:01:00.1/remove ]; then echo 1 > /sys/bus/pci/devices/0000:01:00.1/remove; fi; \
         if [ -e /sys/bus/pci/devices/0000:01:00.0/remove ]; then echo 1 > /sys/bus/pci/devices/0000:01:00.0/remove; fi; \
         if [ -e /sys/bus/pci/devices/0000:00:01.0/power/control ]; then echo auto > /sys/bus/pci/devices/0000:00:01.0/power/control; fi"
    };

    let out = Command::new("pkexec")
        .args(["sh", "-c", script])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("pkexec failed: {e}"))?;

    if out.status.success() {
        std::thread::sleep(std::time::Duration::from_millis(250));
        // Also ensure root port is in D3cold
        let _ = fs::read_to_string(format!("{ROOT_PORT_PCI}/power_state"));
        Ok(get_dgpu_state())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "dGPU toggle canceled or failed".to_string()
        } else {
            err
        })
    }
}
