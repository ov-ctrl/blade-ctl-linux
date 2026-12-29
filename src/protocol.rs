use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::fs;
use std::thread;
use std::time::Duration;

pub const RAZER_VID: u16 = 0x1532;
pub const BLADE_15_2023_PID: u16 = 0x029E;

const REPORT_LEN: usize = 90;
const TX_ID: u8 = 0x1F;

pub const MATRIX_ROWS: usize = 6;
pub const MATRIX_COLS: usize = 16;

/// Returns true if the laptop is currently running on battery (DC power), false if plugged into AC.
pub fn is_on_battery_power() -> bool {
    // Fast path: standard Razer Blade ACPI AC adapter node
    if let Ok(val) = fs::read_to_string("/sys/class/power_supply/AC0/online") {
        return val.trim() == "0";
    }
    // Generic fallback: scan `/sys/class/power_supply/*` for any Mains adapter
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(kind) = fs::read_to_string(path.join("type")) {
                if kind.trim().eq_ignore_ascii_case("Mains") {
                    if let Ok(online) = fs::read_to_string(path.join("online")) {
                        return online.trim() == "0";
                    }
                }
            }
        }
    }
    false
}

/// Official Razer Synapse 4 Performance Modes for PID 670 (Razer Blade 15 2023, f_000023 & Module 34737).
/// On AC power: Balanced = 0x00, Silent = 0x05, Custom = 0x04.
/// On Battery (DC) power: Balanced = 0x06 (Balanced DC), Silent = 0x05 (unlocked on DC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceMode {
    Balanced,
    Silent,
    Custom,
}

impl PerformanceMode {
    pub fn from_byte(b: u8) -> Self {
        match b {
            0x04 => Self::Custom,
            0x05 => Self::Silent,
            // 0x00 = Balanced (AC), 0x06 = Balanced (DC / Battery)
            _ => Self::Balanced,
        }
    }

    pub fn to_byte(self, on_battery: bool) -> u8 {
        match self {
            Self::Silent => 0x05,
            Self::Balanced => {
                if on_battery {
                    0x06
                } else {
                    0x00
                }
            }
            Self::Custom => {
                if on_battery {
                    0x06
                } else {
                    0x04
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::Silent => "Silent",
            Self::Custom => "Custom",
        }
    }

    pub fn next_cycle(self, on_battery: bool) -> Self {
        if on_battery {
            match self {
                Self::Silent => Self::Balanced,
                _ => Self::Silent,
            }
        } else {
            match self {
                Self::Balanced => Self::Silent,
                Self::Silent => Self::Custom,
                Self::Custom => Self::Balanced,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoostLevel {
    Low = 0,
    Medium = 1,
    High = 2,
    Boost = 3,
}

impl BoostLevel {
    pub fn from_byte(b: u8) -> Self {
        match b {
            0 => Self::Low,
            1 => Self::Medium,
            2 => Self::High,
            _ => Self::Boost,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Boost => "Boost",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogoMode {
    Off,
    Static,
    Breathing,
}

/// Official PID 670 (Razer Blade 15 2023) 12 Quick Effects from Synapse 4 (f_000023 QUICK_EFFECTS) + Chroma Studio
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightingEffect {
    Off,
    Static,
    BreathingSingle,
    BreathingDual,
    BreathingRandom,
    Spectrum,
    WaveLeft,
    WaveRight,
    Reactive,
    Ripple,
    StarlightSingle,
    StarlightDual,
    StarlightRandom,
    Fire,
    Wheel,
    Tidal,
    AudioMeter,
    AmbientAwareness,
    ChromaStudio,
}

impl LightingEffect {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off (Вимкнено)",
            Self::Static => "Static (Статичний)",
            Self::BreathingSingle => "Breathing — 1 колір (Дихання)",
            Self::BreathingDual => "Breathing — 2 кольори (Дихання)",
            Self::BreathingRandom => "Breathing — Випадкові кольори",
            Self::Spectrum => "Spectrum Cycling (Цикл спектра)",
            Self::WaveLeft => "Wave — Вліво (Хвиля)",
            Self::WaveRight => "Wave — Вправо (Хвиля)",
            Self::Reactive => "Reactive (Реактивний післясвіт)",
            Self::Ripple => "Ripple (Хвилі від натискання)",
            Self::StarlightSingle => "Starlight — 1 колір (Зоряне небо)",
            Self::StarlightDual => "Starlight — 2 кольори (Зоряне небо)",
            Self::StarlightRandom => "Starlight — Випадкові кольори",
            Self::Fire => "Fire (Вогонь)",
            Self::Wheel => "Wheel (Кольорове колесо)",
            Self::Tidal => "Tidal (Приплив)",
            Self::AudioMeter => "Audio Meter (Аудіометр)",
            Self::AmbientAwareness => "Ambient Awareness (Кольори екрана)",
            Self::ChromaStudio => "Chroma Studio (Поклавішно + Шари)",
        }
    }

    pub const QUICK_EFFECTS: &'static [LightingEffect] = &[
        LightingEffect::Off,
        LightingEffect::Static,
        LightingEffect::BreathingSingle,
        LightingEffect::BreathingDual,
        LightingEffect::BreathingRandom,
        LightingEffect::Spectrum,
        LightingEffect::WaveLeft,
        LightingEffect::WaveRight,
        LightingEffect::Reactive,
        LightingEffect::Ripple,
        LightingEffect::StarlightSingle,
        LightingEffect::StarlightDual,
        LightingEffect::StarlightRandom,
        LightingEffect::Fire,
        LightingEffect::Wheel,
        LightingEffect::Tidal,
        LightingEffect::AudioMeter,
        LightingEffect::AmbientAwareness,
        LightingEffect::ChromaStudio,
    ];
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct RazerReport {
    pub status: u8,
    pub transaction_id: u8,
    pub remaining_packets: u16,
    pub protocol_type: u8,
    pub data_size: u8,
    pub command_class: u8,
    pub command_id: u8,
    pub arguments: [u8; 80],
    pub crc: u8,
    pub reserved: u8,
}

impl RazerReport {
    pub fn new(command_class: u8, command_id: u8, args: &[u8]) -> Self {
        Self::new_with_size(command_class, command_id, args, args.len() as u8)
    }

    pub fn new_with_size(command_class: u8, command_id: u8, args: &[u8], data_size: u8) -> Self {
        let mut arguments = [0u8; 80];
        let len = args.len().min(80);
        arguments[..len].copy_from_slice(&args[..len]);
        Self {
            status: 0x00,
            transaction_id: TX_ID,
            remaining_packets: 0x0000,
            protocol_type: 0x00,
            data_size,
            command_class,
            command_id,
            arguments,
            crc: 0x00,
            reserved: 0x00,
        }
    }

    pub fn to_bytes(&self) -> [u8; REPORT_LEN] {
        let mut buf = [0u8; REPORT_LEN];
        buf[0] = self.status;
        buf[1] = self.transaction_id;
        buf[2] = (self.remaining_packets >> 8) as u8;
        buf[3] = (self.remaining_packets & 0xFF) as u8;
        buf[4] = self.protocol_type;
        buf[5] = self.data_size;
        buf[6] = self.command_class;
        buf[7] = self.command_id;
        buf[8..88].copy_from_slice(&self.arguments);

        let mut crc = 0u8;
        for &b in &buf[2..88] {
            crc ^= b;
        }
        buf[88] = crc;
        buf[89] = self.reserved;
        buf
    }

    pub fn from_bytes(buf: &[u8]) -> Option<Self> {
        if buf.len() < REPORT_LEN {
            return None;
        }
        let mut arguments = [0u8; 80];
        arguments.copy_from_slice(&buf[8..88]);
        Some(Self {
            status: buf[0],
            transaction_id: buf[1],
            remaining_packets: ((buf[2] as u16) << 8) | (buf[3] as u16),
            protocol_type: buf[4],
            data_size: buf[5],
            command_class: buf[6],
            command_id: buf[7],
            arguments,
            crc: buf[88],
            reserved: buf[89],
        })
    }
}

pub struct BladeDevice {
    device: HidDevice,
    pub interface_info: String,
    pub is_custom_frame_mode: bool,
    tx_counter: u8,
    frame_keepalive_counter: u32,
}

impl BladeDevice {
    #[allow(dead_code)]
    pub fn list_interfaces() -> Result<Vec<String>, String> {
        let api = HidApi::new().map_err(|e| format!("HID init error: {e}"))?;
        let mut out = Vec::new();
        for info in api.device_list() {
            if info.vendor_id() == RAZER_VID && info.product_id() == BLADE_15_2023_PID {
                out.push(format!(
                    "iface={} usage_page=0x{:04X} usage=0x{:04X} path={:?}",
                    info.interface_number(),
                    info.usage_page(),
                    info.usage(),
                    info.path()
                ));
            }
        }
        Ok(out)
    }

    /// Opens the Razer Blade 15 (0x029E) control interface (Synapse claimInterface = 2).
    pub fn open() -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| format!("HID init error: {e}"))?;
        let mut candidates: Vec<_> = api
            .device_list()
            .filter(|d| d.vendor_id() == RAZER_VID && d.product_id() == BLADE_15_2023_PID)
            .collect();

        if candidates.is_empty() {
            return Err("Razer Blade 15 (VID 1532, PID 029E) not found via HID.".to_string());
        }

        // Synapse DeviceManifest_670_0 specifies claimInterface: 2 (usage_page=0x0001, usage=0x0002)
        candidates.sort_by_key(|d| {
            let is_claim2 = if d.interface_number() == 2 { 0 } else { 1 };
            (is_claim2, d.interface_number())
        });

        let mut last_err = String::new();
        for info in candidates {
            match info.open_device(&api) {
                Ok(dev) => {
                    let desc = format!(
                        "iface={} usage_page=0x{:04X} usage=0x{:04X}",
                        info.interface_number(),
                        info.usage_page(),
                        info.usage()
                    );
                    let mut blade = Self {
                        device: dev,
                        interface_info: desc,
                        is_custom_frame_mode: false,
                        tx_counter: 1,
                        frame_keepalive_counter: 0,
                    };
                    let probe = RazerReport::new(0x00, 0x81, &[0x00, 0x00]);
                    if let Ok(resp) = blade.send_report(&probe) {
                        if resp.status == 0x02 || resp.status == 0x05 {
                            return Ok(blade);
                        }
                    }
                    let probe2 = RazerReport::new(0x0D, 0x82, &[0x01, 0x01, 0x00, 0x00]);
                    if let Ok(resp) = blade.send_report(&probe2) {
                        if resp.status == 0x02 {
                            return Ok(blade);
                        }
                    }
                    last_err = format!(
                        "Opened {} but no valid Razer report response",
                        blade.interface_info
                    );
                }
                Err(e) => {
                    last_err = format!(
                        "Failed to open iface={} (usage_page=0x{:04X}): {}",
                        info.interface_number(),
                        info.usage_page(),
                        e
                    );
                }
            }
        }

        Err(format!(
            "Could not open a responding Razer HID interface. Last error: {last_err}"
        ))
    }

    fn next_tx_id(&mut self) -> u8 {
        let id = self.tx_counter;
        self.tx_counter = (self.tx_counter % 31) + 1;
        id
    }

    /// Sends a feature report and verifies the transfer-in response (matching Synapse 4 checkUSBTransferIn = true).
    pub fn send_report(&mut self, report: &RazerReport) -> Result<RazerReport, String> {
        let mut rep = report.clone();
        rep.transaction_id = self.next_tx_id();
        let raw = rep.to_bytes();
        let mut send_buf = [0u8; REPORT_LEN + 1];
        send_buf[0] = 0x00; // reportId = 0
        send_buf[1..].copy_from_slice(&raw);

        for attempt in 0..6 {
            self.device
                .send_feature_report(&send_buf)
                .map_err(|e| format!("send_feature_report failed: {e}"))?;

            // Synapse 4 sleepTimeBetweenOutIn = 5ms
            thread::sleep(Duration::from_millis(5 + attempt * 6));

            let mut recv_buf = [0u8; REPORT_LEN + 1];
            recv_buf[0] = 0x00;
            let n = self
                .device
                .get_feature_report(&mut recv_buf)
                .map_err(|e| format!("get_feature_report failed: {e}"))?;

            if n < REPORT_LEN {
                return Err(format!("Short feature report: {n} bytes"));
            }

            let slice = if n >= REPORT_LEN + 1 {
                &recv_buf[1..REPORT_LEN + 1]
            } else {
                &recv_buf[0..REPORT_LEN]
            };

            let resp = RazerReport::from_bytes(slice)
                .ok_or_else(|| "Failed to parse Razer report".to_string())?;

            // Busy (0x01) or command mismatch -> retry
            if resp.status == 0x01
                || resp.command_class != rep.command_class
                || resp.command_id != rep.command_id
            {
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            return Ok(resp);
        }

        Err(format!(
            "Command (0x{:02X}, 0x{:02X}) timed out or collided with background Razer process",
            rep.command_class, rep.command_id
        ))
    }

    /// Sends a feature report without reading back (matching Synapse 4 checkUSBTransferIn = false for setChromaFrame).
    pub fn send_report_no_check(&mut self, report: &RazerReport, sleep_after_ms: u64) -> Result<(), String> {
        let mut rep = report.clone();
        rep.transaction_id = self.next_tx_id();
        let raw = rep.to_bytes();
        let mut send_buf = [0u8; REPORT_LEN + 1];
        send_buf[0] = 0x00;
        send_buf[1..].copy_from_slice(&raw);
        self.device
            .send_feature_report(&send_buf)
            .map_err(|e| format!("send_feature_report failed: {e}"))?;
        if sleep_after_ms > 0 {
            thread::sleep(Duration::from_millis(sleep_after_ms));
        }
        Ok(())
    }

    pub fn get_firmware_version(&mut self) -> Result<(u8, u8), String> {
        let req = RazerReport::new(0x00, 0x81, &[0x00, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("Firmware query status: 0x{:02X}", resp.status));
        }
        Ok((resp.arguments[0], resp.arguments[1]))
    }

    /// Queries Device Mode (class 0x00, cmd 0x84, size 2): 0x00 = Normal_Mode (Hardware Fn), 0x03 = Driver_Mode (Synapse Filter Driver).
    pub fn get_device_mode(&mut self) -> Result<(u8, u8), String> {
        let req = RazerReport::new(0x00, 0x84, &[0x00, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("get_device_mode status: 0x{:02X}", resp.status));
        }
        Ok((resp.arguments[0], resp.arguments[1]))
    }

    /// Sets Device Mode (class 0x00, cmd 0x04, size 2):
    /// mode = 0x00 (Normal_Mode: firmware natively executes Fn+F1..F13, Fn+Arrows, Fn+Del/Esc and Fn white overlay).
    /// mode = 0x03 (Driver_Mode: RzDev_029e.sys + mapping_engine.dll intercepts Fn keys).
    pub fn set_device_mode(&mut self, mode: u8, param: u8) -> Result<(), String> {
        self.is_custom_frame_mode = false;
        let req = RazerReport::new(0x00, 0x04, &[mode, param]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("set_device_mode status: 0x{:02X}", resp.status));
        }
        Ok(())
    }

    /// Official Synapse 4 getPerformanceFanModeProfile (Module 50779):
    /// class 0x0D, cmd 0x82, size 4, args = [0x01 (profileId=1), 0x01 (CPU_Fan), 0x00, 0x00]
    pub fn get_power_mode(&mut self) -> Result<(PerformanceMode, bool), String> {
        let req = RazerReport::new(0x0D, 0x82, &[0x01, 0x01, 0x00, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("get_power_mode status: 0x{:02X}", resp.status));
        }
        Ok((
            PerformanceMode::from_byte(resp.arguments[2]),
            resp.arguments[3] == 0x01,
        ))
    }

    /// Official Synapse 4 setThermalFanMode (Module 34737 Ze & gi):
    /// class 0x0D, cmd 0x02, size 4, args = [0x01 (profileId=1), fanId (1, 2), modeByte, fanModeValue]
    /// Note: In Custom mode or on Battery, fanModeValue in 0x0D 0x02 is always 0 (Auto),
    /// while manual_fan (1) is only valid in Balanced or Silent on AC!
    pub fn set_power_mode(
        &mut self,
        mode: PerformanceMode,
        manual_fan: bool,
    ) -> Result<(), String> {
        let on_battery = is_on_battery_power();
        let effective_manual = !on_battery && mode != PerformanceMode::Custom && manual_fan;
        let fan_byte = if effective_manual { 0x01 } else { 0x00 };
        let mode_byte = mode.to_byte(on_battery);
        for zone in [0x01u8, 0x02u8] {
            let req = RazerReport::new(0x0D, 0x02, &[0x01, zone, mode_byte, fan_byte]);
            let resp = self.send_report(&req)?;
            if resp.status != 0x02 {
                return Err(format!(
                    "set_power_mode(zone={zone}) status: 0x{:02X}",
                    resp.status
                ));
            }
        }
        Ok(())
    }

    /// Official Synapse 4 getAdvFanMode / getAdvFanModeWattage (Module 50779):
    /// class 0x0D, cmd 0x87, size 3, args = [0x01 (profileId=1), target (1=CPU, 2=GPU), 0x00]
    pub fn get_boost(&mut self, target: u8) -> Result<BoostLevel, String> {
        let req = RazerReport::new(0x0D, 0x87, &[0x01, target, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!(
                "get_boost(target={target}) status: 0x{:02X}",
                resp.status
            ));
        }
        Ok(BoostLevel::from_byte(resp.arguments[2]))
    }

    /// Official Synapse 4 setAdvFanMode / setAdvFanModeWattage (Module 34737 gi):
    /// class 0x0D, cmd 0x07, size 3, args = [0x01 (profileId=1), target (1=CPU, 2=GPU), level]
    /// Includes Synapse 4 quirk: if target == 1 (CPU) and current boost == level,
    /// first toggle to Medium (1) so the EC re-commits PL1/PL2 limits.
    pub fn set_boost(&mut self, target: u8, level: BoostLevel) -> Result<(), String> {
        if target == 1 {
            if let Ok(cur) = self.get_boost(1) {
                if cur == level {
                    let temp = if level == BoostLevel::Medium {
                        BoostLevel::Low
                    } else {
                        BoostLevel::Medium
                    };
                    let req_tmp = RazerReport::new(0x0D, 0x07, &[0x01, 0x01, temp as u8]);
                    let _ = self.send_report(&req_tmp);
                }
            }
        }
        let req = RazerReport::new(0x0D, 0x07, &[0x01, target, level as u8]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!(
                "set_boost(target={target}) status: 0x{:02X}",
                resp.status
            ));
        }
        Ok(())
    }

    /// Official Synapse 4 getThermalFanCurrentSpeed (Module 28118 / 50779):
    /// class 0x0D, cmd 0x88, size 3, args = [0x01 (classId=1), fanId (1 or 2), 0x00]
    /// Reads ACTUAL live fan speed in RPM!
    pub fn get_live_fan_rpm(&mut self, zone: u8) -> Result<u16, String> {
        let req = RazerReport::new(0x0D, 0x88, &[0x01, zone, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!(
                "get_live_fan_rpm(zone={zone}) status: 0x{:02X}",
                resp.status
            ));
        }
        Ok((resp.arguments[2] as u16) * 100)
    }

    /// Official Synapse 4 getPerformanceFanSpeedProfile (Module 50779):
    /// class 0x0D, cmd 0x81, size 3, args = [0x01 (classId=1), fanId (1 or 2), 0x00]
    /// Reads stored manual target RPM (3400..5200 RPM).
    pub fn get_target_fan_rpm(&mut self, zone: u8) -> Result<u16, String> {
        let req = RazerReport::new(0x0D, 0x81, &[0x01, zone, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!(
                "get_target_fan_rpm(zone={zone}) status: 0x{:02X}",
                resp.status
            ));
        }
        Ok((resp.arguments[2] as u16) * 100)
    }

    /// Official Synapse 4 setThermalFanSpeed (Module 34737 Ze):
    /// class 0x0D, cmd 0x01, size 3, args = [0x01 (classId=1), fanId (1 or 2), rpm / 100]
    /// Official PID 670 range in f_000023: 3400..=5200 RPM (default 4100 RPM).
    pub fn set_fan_rpm(&mut self, rpm: u16) -> Result<(), String> {
        let clamped = rpm.clamp(3400, 5200);
        let val = (clamped / 100) as u8;
        for zone in [0x01u8, 0x02u8] {
            let req = RazerReport::new(0x0D, 0x01, &[0x01, zone, val]);
            let resp = self.send_report(&req)?;
            if resp.status != 0x02 {
                return Err(format!(
                    "set_fan_rpm(zone={zone}) status: 0x{:02X}",
                    resp.status
                ));
            }
        }
        Ok(())
    }

    /// Official Synapse 4 Max Fan Speed Mode in Custom Mode (getPowerModeControl / setPowerModeControl):
    /// class 0x07, cmd 0x8F (Get) / 0x0F (Set), size 1, bit 0x02 (maxFanSpeedModeEnabled = 2).
    pub fn get_max_fan_speed_mode(&mut self) -> Result<bool, String> {
        let req = RazerReport::new(0x07, 0x8F, &[0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("get_max_fan_speed_mode status: 0x{:02X}", resp.status));
        }
        Ok((resp.arguments[0] & 0x02) != 0)
    }

    pub fn set_max_fan_speed_mode(&mut self, enabled: bool) -> Result<(), String> {
        let req_get = RazerReport::new(0x07, 0x8F, &[0x00]);
        let cur = match self.send_report(&req_get) {
            Ok(r) if r.status == 0x02 => r.arguments[0],
            _ => 0x00,
        };
        let next = if enabled { cur | 0x02 } else { cur & !0x02 };
        let req_set = RazerReport::new(0x07, 0x0F, &[next]);
        let resp = self.send_report(&req_set)?;
        if resp.status != 0x02 {
            return Err(format!("set_max_fan_speed_mode status: 0x{:02X}", resp.status));
        }
        Ok(())
    }

    /// Official PID 670 LED Brightness (Module 3477 & 16228: class 0x03, cmd 0x83 / 0x03, size 3):
    /// args = [0x01 (profileId=1), 0x05 (Backlight_LED), raw_0_255]
    pub fn get_brightness(&mut self) -> Result<u8, String> {
        let req = RazerReport::new(0x03, 0x83, &[0x01, 0x05, 0x00]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("get_brightness status: 0x{:02X}", resp.status));
        }
        Ok(resp.arguments[2])
    }

    pub fn set_brightness(&mut self, brightness: u8) -> Result<(), String> {
        let req = RazerReport::new(0x03, 0x03, &[0x01, 0x05, brightness]);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!("set_brightness status: 0x{:02X}", resp.status));
        }
        Ok(())
    }

    /// Official PID 670 Logo LED Control (Module 34737 Qe):
    /// Uses profileId = 0x00 (NOSTORE), ledId = 0x04 (Logo_LED).
    /// Order in Synapse 4 Qe:
    /// 1) setLedEffect(0, 4, effect) -> class 0x03, cmd 0x02, [0x00, 0x04, 0x00 (Static) or 0x02 (Breathing)]
    /// 2) setLedState(0, 4, state)   -> class 0x03, cmd 0x00, [0x00, 0x04, 0x00 (Off) or 0x01 (On)]
    pub fn get_logo_mode(&mut self) -> Result<LogoMode, String> {
        let req_state = RazerReport::new(0x03, 0x80, &[0x00, 0x04, 0x00]);
        let resp_state = self.send_report(&req_state)?;
        if resp_state.status != 0x02 {
            return Err(format!("get_logo_state status: 0x{:02X}", resp_state.status));
        }
        if resp_state.arguments[2] == 0x00 {
            return Ok(LogoMode::Off);
        }
        let req_eff = RazerReport::new(0x03, 0x82, &[0x00, 0x04, 0x00]);
        if let Ok(resp_eff) = self.send_report(&req_eff) {
            if resp_eff.status == 0x02 && resp_eff.arguments[2] == 0x02 {
                return Ok(LogoMode::Breathing);
            }
        }
        Ok(LogoMode::Static)
    }

    pub fn set_logo_mode(&mut self, mode: LogoMode) -> Result<(), String> {
        let (state, effect) = match mode {
            LogoMode::Off => (0x00u8, 0x00u8),
            LogoMode::Static => (0x01u8, 0x00u8),
            LogoMode::Breathing => (0x01u8, 0x02u8),
        };
        let req_eff = RazerReport::new(0x03, 0x02, &[0x00, 0x04, effect]);
        let resp_eff = self.send_report(&req_eff)?;
        if resp_eff.status != 0x02 {
            return Err(format!("set_logo_effect status: 0x{:02X}", resp_eff.status));
        }
        let req_state = RazerReport::new(0x03, 0x00, &[0x00, 0x04, state]);
        let resp_state = self.send_report(&req_state)?;
        if resp_state.status != 0x02 {
            return Err(format!("set_logo_state status: 0x{:02X}", resp_state.status));
        }
        Ok(())
    }

    /// Official PID 670 Set LED Matrix RGB Effect (class 0x03, cmd 0x0A, from Synapse 4 Module 3477/16228)
    pub fn set_hardware_matrix_effect(
        &mut self,
        effect: LightingEffect,
        rgb1: [u8; 3],
        rgb2: [u8; 3],
        speed: u8,
    ) -> Result<(), String> {
        let [r1, g1, b1] = rgb1;
        let [r2, g2, b2] = rgb2;
        let spd = speed.clamp(1, 4);

        let (args, size): (Vec<u8>, u8) = match effect {
            LightingEffect::Off => (vec![0x00], 1),
            LightingEffect::WaveLeft => (vec![0x01, 0x01], 2),
            LightingEffect::WaveRight => (vec![0x01, 0x02], 2),
            LightingEffect::Reactive => (vec![0x02, spd, r1, g1, b1], 5),
            LightingEffect::BreathingSingle => (vec![0x03, 0x01, r1, g1, b1], 5),
            LightingEffect::BreathingDual => (vec![0x03, 0x02, r1, g1, b1, r2, g2, b2], 8),
            LightingEffect::BreathingRandom => (vec![0x03, 0x03], 2),
            LightingEffect::Spectrum => (vec![0x04], 1),
            LightingEffect::Static => (vec![0x06, r1, g1, b1], 4),
            LightingEffect::StarlightSingle => {
                (vec![25, 0x01, spd.clamp(1, 3), r1, g1, b1, 0, 0, 0], 9)
            }
            LightingEffect::StarlightDual => {
                (vec![25, 0x02, spd.clamp(1, 3), r1, g1, b1, r2, g2, b2], 9)
            }
            LightingEffect::StarlightRandom => {
                (vec![25, 0x03, spd.clamp(1, 3), 0, 0, 0, 0, 0, 0], 9)
            }
            // CustomFrame mode (0x05) for Chroma Studio & software-rendered Quick Effects (Fire, Ripple, Wheel, Tidal, AudioMeter, Ambient)
            _ => (vec![0x05, 0x00], 2),
        };

        self.is_custom_frame_mode = args[0] == 0x05;
        let req = RazerReport::new_with_size(0x03, 0x0A, &args, size);
        let resp = self.send_report(&req)?;
        if resp.status != 0x02 {
            return Err(format!(
                "set_hardware_matrix_effect status: 0x{:02X}",
                resp.status
            ));
        }
        Ok(())
    }

    pub fn reset_custom_frame_mode(&mut self) {
        self.is_custom_frame_mode = false;
    }

    /// Exact 1:1 Synapse 4 `rzDevice25LedMatrixSkipSetEffect` (`lighting_driver_v1.9.14.0.dll`) frame writer:
    /// 1) Sends `0x03, 0x0A, [0x05, 0x00]` ONCE when entering CustomFrame mode (`skipSetCustomEffect = true` —
    ///    sending `0x03, 0x0A` on every frame blanks the LED matrix on PID 670!).
    /// 2) Streams rows `0..5` via `0x03, 0x0B` (`size = 52`, `args = [0xFF, row, 0x00, 0x0F, ...48 RGB]`)
    ///    with 1ms delay ONLY between rows `0..4` (`row_idx + 1 < MATRIX_ROWS`).
    pub fn apply_chroma_matrix(
        &mut self,
        matrix: &[[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS],
    ) -> Result<(), String> {
        if !self.is_custom_frame_mode {
            let req_mode = RazerReport::new_with_size(0x03, 0x0A, &[0x05, 0x00], 2);
            let _ = self.send_report(&req_mode);
            self.is_custom_frame_mode = true;
        }
        self.frame_keepalive_counter = self.frame_keepalive_counter.wrapping_add(1);

        for (row_idx, row_colors) in matrix.iter().enumerate() {
            let mut args = [0u8; 4 + MATRIX_COLS * 3]; // 52 bytes
            args[0] = 0xFF; // frameId = 255
            args[1] = row_idx as u8;
            args[2] = 0x00; // start col = 0
            args[3] = (MATRIX_COLS - 1) as u8; // end col = 15
            for (col_idx, &[r, g, b]) in row_colors.iter().enumerate() {
                let base = 4 + col_idx * 3;
                args[base] = r;
                args[base + 1] = g;
                args[base + 2] = b;
            }
            let req = RazerReport::new_with_size(0x03, 0x0B, &args, 52);
            let delay = if row_idx + 1 < MATRIX_ROWS { 1 } else { 0 };
            self.send_report_no_check(&req, delay)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn razer_report_crc_and_roundtrip() {
        let rep = RazerReport::new(0x0D, 0x02, &[0x01, 0x01, 0x05, 0x00]);
        let raw = rep.to_bytes();
        assert_eq!(raw.len(), REPORT_LEN);
        assert_eq!(raw[5], 4);
        assert_eq!(raw[6], 0x0D);
        assert_eq!(raw[7], 0x02);

        let mut expected_crc = 0u8;
        for &b in &raw[2..88] {
            expected_crc ^= b;
        }
        assert_eq!(raw[88], expected_crc);

        let parsed = RazerReport::from_bytes(&raw).expect("valid report");
        assert_eq!(parsed.command_class, 0x0D);
        assert_eq!(parsed.command_id, 0x02);
        assert_eq!(&parsed.arguments[..4], &[0x01, 0x01, 0x05, 0x00]);
    }

    #[test]
    fn performance_mode_bytes_and_cycling() {
        // AC power
        assert_eq!(PerformanceMode::Balanced.to_byte(false), 0x00);
        assert_eq!(PerformanceMode::Silent.to_byte(false), 0x05);
        assert_eq!(PerformanceMode::Custom.to_byte(false), 0x04);
        assert_eq!(PerformanceMode::Balanced.next_cycle(false), PerformanceMode::Silent);
        assert_eq!(PerformanceMode::Silent.next_cycle(false), PerformanceMode::Custom);
        assert_eq!(PerformanceMode::Custom.next_cycle(false), PerformanceMode::Balanced);

        // Battery DC power
        assert_eq!(PerformanceMode::Balanced.to_byte(true), 0x06);
        assert_eq!(PerformanceMode::Silent.to_byte(true), 0x05);
        assert_eq!(PerformanceMode::Custom.to_byte(true), 0x06);
        assert_eq!(PerformanceMode::Balanced.next_cycle(true), PerformanceMode::Silent);
        assert_eq!(PerformanceMode::Silent.next_cycle(true), PerformanceMode::Balanced);
    }
}
