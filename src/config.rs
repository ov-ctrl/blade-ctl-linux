use crate::chroma::ChromaProfile;
use crate::protocol::{BoostLevel, LightingEffect, LogoMode, PerformanceMode};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub performance_mode: PerformanceMode,
    pub cpu_boost: BoostLevel,
    pub gpu_boost: BoostLevel,
    pub manual_fan: bool,
    pub fan_rpm: u16,
    pub max_fan_speed_mode: bool,
    pub brightness: u8,
    pub lighting_effect: LightingEffect,
    pub rgb_color1: [u8; 3],
    pub rgb_color2: [u8; 3],
    pub effect_speed: u8,
    pub logo_mode: LogoMode,
    pub logo_mode_battery: LogoMode,
    #[serde(alias = "two_mode_brightness")]
    pub two_mode_logo: bool,
    pub off_on_display_off: bool,
    pub fn_multimedia_primary: bool,
    pub chroma_profiles: Vec<ChromaProfile>,
    pub active_chroma_profile: usize,
    pub refresh_rate_hz: Option<u32>,
    pub dgpu_eco_off: bool,
    pub apply_on_startup: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            performance_mode: PerformanceMode::Balanced,
            cpu_boost: BoostLevel::Medium,
            gpu_boost: BoostLevel::Medium,
            manual_fan: false,
            fan_rpm: 4100,
            max_fan_speed_mode: false,
            brightness: 180,
            lighting_effect: LightingEffect::Static,
            rgb_color1: [68, 214, 44],
            rgb_color2: [0, 195, 255],
            effect_speed: 2,
            logo_mode: LogoMode::Static,
            logo_mode_battery: LogoMode::Off,
            two_mode_logo: true,
            off_on_display_off: true,
            fn_multimedia_primary: false,
            chroma_profiles: vec![
                ChromaProfile::preset_razer_gamer(),
                ChromaProfile::preset_cyberpunk(),
                ChromaProfile::preset_fire_matrix(),
                ChromaProfile::preset_vaporwave(),
                ChromaProfile::preset_emerald_stealth(),
            ],
            active_chroma_profile: 0,
            refresh_rate_hz: None,
            dgpu_eco_off: false,
            apply_on_startup: true,
        }
    }
}

impl AppConfig {
    pub fn logo_for_power(&self, on_battery: bool) -> LogoMode {
        if self.two_mode_logo && on_battery {
            self.logo_mode_battery
        } else {
            self.logo_mode
        }
    }

    pub fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("io", "blade-ctl", "blade-ctl")
            .map(|d| d.config_dir().join("config.json"))
    }

    pub fn exists_on_disk() -> bool {
        Self::config_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(data) => {
                let mut cfg: Self = serde_json::from_str(&data).unwrap_or_default();
                if cfg.chroma_profiles.is_empty() {
                    cfg.chroma_profiles = Self::default().chroma_profiles;
                }
                if cfg.active_chroma_profile >= cfg.chroma_profiles.len() {
                    cfg.active_chroma_profile = 0;
                }
                cfg.fan_rpm = cfg.fan_rpm.clamp(3400, 5200);
                cfg
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path().ok_or("Could not resolve config directory")?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        let tmp_path = path.with_extension("json.tmp");
        if fs::write(&tmp_path, &json).is_ok() && fs::rename(&tmp_path, &path).is_ok() {
            return Ok(());
        }
        fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_and_backwards_compat() {
        let mut cfg = AppConfig::default();
        cfg.performance_mode = PerformanceMode::Custom;
        cfg.cpu_boost = BoostLevel::Boost;
        cfg.gpu_boost = BoostLevel::High;
        cfg.max_fan_speed_mode = true;
        cfg.fan_rpm = 5100;
        cfg.brightness = 0;
        cfg.logo_mode = LogoMode::Static;
        cfg.logo_mode_battery = LogoMode::Off;
        cfg.refresh_rate_hz = Some(240);

        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        let loaded: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(loaded.performance_mode, PerformanceMode::Custom);
        assert_eq!(loaded.cpu_boost, BoostLevel::Boost);
        assert_eq!(loaded.gpu_boost, BoostLevel::High);
        assert!(loaded.max_fan_speed_mode);
        assert_eq!(loaded.fan_rpm, 5100);
        assert_eq!(loaded.brightness, 0);
        assert_eq!(loaded.logo_for_power(false), LogoMode::Static);
        assert_eq!(loaded.logo_for_power(true), LogoMode::Off);
        assert_eq!(loaded.refresh_rate_hz, Some(240));

        // Legacy JSON with `brightness_battery` and `two_mode_brightness` migrates cleanly
        let legacy: AppConfig = serde_json::from_str(
            r#"{"performance_mode":"Silent","brightness":170,"brightness_battery":0,"two_mode_brightness":true,"logo_mode":"Static","logo_mode_battery":"Off"}"#,
        )
        .unwrap();
        assert_eq!(legacy.performance_mode, PerformanceMode::Silent);
        assert_eq!(legacy.brightness, 170);
        assert!(legacy.two_mode_logo);
        assert_eq!(legacy.logo_for_power(false), LogoMode::Static);
        assert_eq!(legacy.logo_for_power(true), LogoMode::Off);
    }
}
