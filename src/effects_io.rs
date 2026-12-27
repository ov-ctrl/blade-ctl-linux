use crate::protocol::{MATRIX_COLS, MATRIX_ROWS};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

static START_EPOCH: OnceLock<Instant> = OnceLock::new();
static KEY_EFFECTS_ACTIVE: AtomicBool = AtomicBool::new(false);
static AUDIO_METER_ACTIVE: AtomicBool = AtomicBool::new(false);
static AUDIO_WAKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn epoch() -> Instant {
    *START_EPOCH.get_or_init(Instant::now)
}

pub fn now_secs() -> f32 {
    epoch().elapsed().as_secs_f32()
}

fn now_ms_u64() -> u64 {
    epoch().elapsed().as_millis() as u64 + 1
}

/// Enables/disables instant engine wakeups on keystrokes (only needed when `Reactive` or `Ripple` is active).
pub fn set_key_effects_active(active: bool) {
    KEY_EFFECTS_ACTIVE.store(active, Ordering::Relaxed);
}

/// Enables/disables the background PipeWire/PulseAudio meter worker so it sleeps at 0.00% CPU when not using `AudioMeter`.
pub fn set_audio_meter_active(active: bool) {
    let prev = AUDIO_METER_ACTIVE.swap(active, Ordering::Relaxed);
    if prev != active {
        let (mtx, cvar) = AUDIO_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
        if let Ok(mut g) = mtx.lock() {
            *g = active;
            if active {
                cvar.notify_all();
            }
        }
        if !active {
            AUDIO_PEAK_BITS.store(0.0_f32.to_bits(), Ordering::Relaxed);
            AUDIO_HOLD_BITS.store(0.0_f32.to_bits(), Ordering::Relaxed);
        }
    }
}

/// Per-key held state and last activity timestamp (in ms since `epoch()`, 0 = never pressed)
static KEY_HELD: [[AtomicBool; MATRIX_COLS]; MATRIX_ROWS] =
    [const { [const { AtomicBool::new(false) }; MATRIX_COLS] }; MATRIX_ROWS];
static KEY_LAST_MS: [[AtomicU64; MATRIX_COLS]; MATRIX_ROWS] =
    [const { [const { AtomicU64::new(0) }; MATRIX_COLS] }; MATRIX_ROWS];
static LAST_ANY_KEY_MS: AtomicU64 = AtomicU64::new(0);
static HELD_KEY_COUNT: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy)]
pub struct RippleEvent {
    pub x_units: f32,
    pub y_units: f32,
    pub start_secs: f32,
    pub hue_seed: f32,
}

static RIPPLES: OnceLock<Mutex<Vec<RippleEvent>>> = OnceLock::new();
static RIPPLE_COUNTER: AtomicU32 = AtomicU32::new(0);

fn ripples_buf() -> &'static Mutex<Vec<RippleEvent>> {
    RIPPLES.get_or_init(|| Mutex::new(Vec::with_capacity(32)))
}

/// Fast O(1) check returning `true` while any key is currently held or within `window_ms` of release
/// (used so `Reactive` and `Ripple` stop streaming 25 FPS USB frames once all keys/waves have faded to black!).
pub fn has_recent_key_activity(window_ms: u64) -> bool {
    if HELD_KEY_COUNT.load(Ordering::Relaxed) > 0 {
        return true;
    }
    let last = LAST_ANY_KEY_MS.load(Ordering::Relaxed);
    if last == 0 {
        return false;
    }
    now_ms_u64().saturating_sub(last) <= window_ms
}

/// Records a physical keyboard press/release from Linux `evdev` for `Reactive` and `Ripple` effects.
pub fn record_linux_key_event(keycode: u16, is_down: bool) {
    if !KEY_EFFECTS_ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let Some((row, col)) = map_evdev_to_blade_matrix(keycode) else {
        return;
    };

    let ms = now_ms_u64();
    LAST_ANY_KEY_MS.store(ms, Ordering::Relaxed);

    if is_down {
        let was_held = KEY_HELD[row][col].swap(true, Ordering::Relaxed);
        KEY_LAST_MS[row][col].store(ms, Ordering::Relaxed);

        if !was_held {
            HELD_KEY_COUNT.fetch_add(1, Ordering::Relaxed);
            let (x_units, y_units) = crate::chroma::physical_key_units(row, col);
            let t = now_secs();
            let seq = RIPPLE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let hue_seed = ((seq as f32) * 67.3) % 360.0;
            if let Ok(mut list) = ripples_buf().lock() {
                list.retain(|ev| (t - ev.start_secs) < 2.2);
                if list.len() >= 28 {
                    list.remove(0);
                }
                list.push(RippleEvent {
                    x_units,
                    y_units,
                    start_secs: t,
                    hue_seed,
                });
            }
            crate::power_monitor::wake_engine();
        }
    } else {
        let was_held = KEY_HELD[row][col].swap(false, Ordering::Relaxed);
        if was_held {
            loop {
                let cur = HELD_KEY_COUNT.load(Ordering::Relaxed);
                if cur == 0
                    || HELD_KEY_COUNT
                        .compare_exchange_weak(cur, cur - 1, Ordering::Relaxed, Ordering::Relaxed)
                        .is_ok()
                {
                    break;
                }
            }
        }
        KEY_LAST_MS[row][col].store(ms, Ordering::Relaxed);
    }
}

/// Returns `[0.0 ..= 1.0]` reactive intensity for key `(row, col)` given fade duration in seconds.
pub fn key_reactive_intensity(row: usize, col: usize, fade_secs: f32) -> f32 {
    if KEY_HELD[row][col].load(Ordering::Relaxed) {
        return 1.0;
    }
    let last = KEY_LAST_MS[row][col].load(Ordering::Relaxed);
    if last == 0 {
        return 0.0;
    }
    let cur = now_ms_u64();
    let age_secs = (cur.saturating_sub(last) as f32) / 1000.0;
    if age_secs >= fade_secs {
        0.0
    } else {
        let x = 1.0 - (age_secs / fade_secs);
        x * x
    }
}

pub fn active_ripples_snapshot() -> Vec<RippleEvent> {
    let t = now_secs();
    if let Ok(mut list) = ripples_buf().lock() {
        list.retain(|ev| (t - ev.start_secs) < 2.2);
        list.clone()
    } else {
        Vec::new()
    }
}

/// Maps Linux `input-event-codes.h` (`KEY_*`) to Razer Blade 15 (RZ09-0485) `(dev_row, dev_col)`.
fn map_evdev_to_blade_matrix(code: u16) -> Option<(usize, usize)> {
    match code {
        // Row 0: Esc, F1..F12, Del/Ins
        1 => Some((0, 1)),          // KEY_ESC
        59 => Some((0, 2)),         // KEY_F1
        60 => Some((0, 3)),         // KEY_F2
        61 => Some((0, 4)),         // KEY_F3
        62 => Some((0, 5)),         // KEY_F4
        63 => Some((0, 6)),         // KEY_F5
        64 => Some((0, 7)),         // KEY_F6
        65 => Some((0, 8)),         // KEY_F7
        66 => Some((0, 9)),         // KEY_F8
        67 => Some((0, 10)),        // KEY_F9
        68 => Some((0, 11)),        // KEY_F10
        87 => Some((0, 12)),        // KEY_F11
        88 => Some((0, 13)),        // KEY_F12
        111 | 110 => Some((0, 14)), // KEY_DELETE / KEY_INSERT

        // Row 1: `, 1..0, -, =, Backspace
        41 => Some((1, 1)),  // KEY_GRAVE
        2 => Some((1, 2)),   // KEY_1
        3 => Some((1, 3)),   // KEY_2
        4 => Some((1, 4)),   // KEY_3
        5 => Some((1, 5)),   // KEY_4
        6 => Some((1, 6)),   // KEY_5
        7 => Some((1, 7)),   // KEY_6
        8 => Some((1, 8)),   // KEY_7
        9 => Some((1, 9)),   // KEY_8
        10 => Some((1, 10)), // KEY_9
        11 => Some((1, 11)), // KEY_0
        12 => Some((1, 12)), // KEY_MINUS
        13 => Some((1, 13)), // KEY_EQUAL
        14 => Some((1, 15)), // KEY_BACKSPACE

        // Row 2: Tab, Q..P, [, ], \
        15 => Some((2, 1)),  // KEY_TAB
        16 => Some((2, 2)),  // KEY_Q
        17 => Some((2, 3)),  // KEY_W
        18 => Some((2, 4)),  // KEY_E
        19 => Some((2, 5)),  // KEY_R
        20 => Some((2, 6)),  // KEY_T
        21 => Some((2, 7)),  // KEY_Y
        22 => Some((2, 8)),  // KEY_U
        23 => Some((2, 9)),  // KEY_I
        24 => Some((2, 10)), // KEY_O
        25 => Some((2, 11)), // KEY_P
        26 => Some((2, 12)), // KEY_LEFTBRACE
        27 => Some((2, 13)), // KEY_RIGHTBRACE
        43 => Some((2, 15)), // KEY_BACKSLASH

        // Row 3: Caps, A..L, ;, ', Enter
        58 => Some((3, 1)),  // KEY_CAPSLOCK
        30 => Some((3, 2)),  // KEY_A
        31 => Some((3, 3)),  // KEY_S
        32 => Some((3, 4)),  // KEY_D
        33 => Some((3, 5)),  // KEY_F
        34 => Some((3, 6)),  // KEY_G
        35 => Some((3, 7)),  // KEY_H
        36 => Some((3, 8)),  // KEY_J
        37 => Some((3, 9)),  // KEY_K
        38 => Some((3, 10)), // KEY_L
        39 => Some((3, 11)), // KEY_SEMICOLON
        40 => Some((3, 12)), // KEY_APOSTROPHE
        28 => Some((3, 15)), // KEY_ENTER

        // Row 4: LShift, Z..M, comma, period, /, RShift
        42 => Some((4, 1)),  // KEY_LEFTSHIFT
        54 => Some((4, 15)), // KEY_RIGHTSHIFT
        44 => Some((4, 3)),  // KEY_Z
        45 => Some((4, 4)),  // KEY_X
        46 => Some((4, 5)),  // KEY_C
        47 => Some((4, 6)),  // KEY_V
        48 => Some((4, 7)),  // KEY_B
        49 => Some((4, 8)),  // KEY_N
        50 => Some((4, 9)),  // KEY_M
        51 => Some((4, 10)), // KEY_COMMA
        52 => Some((4, 11)), // KEY_DOT
        53 => Some((4, 12)), // KEY_SLASH

        // Row 5: LCtrl, Super, LAlt, Space, RAlt, RCtrl, Arrows
        29 => Some((5, 1)),         // KEY_LEFTCTRL
        97 => Some((5, 11)),        // KEY_RIGHTCTRL
        125 | 126 => Some((5, 3)),  // KEY_LEFTMETA / KEY_RIGHTMETA
        56 => Some((5, 5)),         // KEY_LEFTALT
        100 => Some((5, 9)),        // KEY_RIGHTALT
        57 => Some((5, 6)),         // KEY_SPACE
        105 | 102 => Some((5, 12)), // KEY_LEFT / KEY_HOME
        103 | 104 => Some((5, 13)), // KEY_UP / KEY_PAGEUP
        106 | 107 => Some((5, 14)), // KEY_RIGHT / KEY_END
        108 | 109 => Some((5, 15)), // KEY_DOWN / KEY_PAGEDOWN
        _ => None,
    }
}

// ============================================================================
// AMBIENT AWARENESS — Wayland Screen Color Sampler via `grim -t ppm -s 0.04 -`
// ============================================================================

struct AmbientCache {
    last_capture: Instant,
    matrix: [[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS],
}

static AMBIENT_CACHE: OnceLock<Mutex<AmbientCache>> = OnceLock::new();

pub fn sample_ambient_matrix() -> [[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS] {
    let cache = AMBIENT_CACHE.get_or_init(|| {
        Mutex::new(AmbientCache {
            last_capture: Instant::now() - Duration::from_secs(1),
            matrix: [[[0, 0, 0]; MATRIX_COLS]; MATRIX_ROWS],
        })
    });

    if let Ok(mut guard) = cache.lock() {
        // Rate-limit Wayland screen capture to ~10 FPS for low CPU usage
        if guard.last_capture.elapsed() < Duration::from_millis(95) {
            return guard.matrix;
        }
        guard.last_capture = Instant::now();
        if let Some(sampled) = capture_wayland_ambient_grid() {
            for r in 0..MATRIX_ROWS {
                for c in 0..MATRIX_COLS {
                    for ch in 0..3 {
                        let prev = guard.matrix[r][c][ch] as f32;
                        let next = sampled[r][c][ch] as f32;
                        guard.matrix[r][c][ch] =
                            (prev * 0.45 + next * 0.55).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        return guard.matrix;
    }

    [[[0, 0, 0]; MATRIX_COLS]; MATRIX_ROWS]
}

fn capture_wayland_ambient_grid() -> Option<[[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS]> {
    let out = Command::new("grim")
        .args(["-t", "ppm", "-s", "0.04", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let data = &out.stdout;
    // Parse binary PPM P6 header: "P6\n<width> <height>\n<maxval>\n<RGB bytes>"
    let mut i = 0usize;
    let mut tokens: Vec<&[u8]> = Vec::with_capacity(4);
    while tokens.len() < 4 && i < data.len() {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < data.len() && data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < data.len() && !data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i > start {
            tokens.push(&data[start..i]);
        }
    }
    if tokens.len() < 4 || tokens[0] != b"P6" {
        return None;
    }
    // Skip single whitespace byte after maxval
    if i < data.len() && data[i].is_ascii_whitespace() {
        i += 1;
    }
    let w: usize = std::str::from_utf8(tokens[1]).ok()?.parse().ok()?;
    let h: usize = std::str::from_utf8(tokens[2]).ok()?.parse().ok()?;
    if w == 0 || h == 0 || data.len() < i + w * h * 3 {
        return None;
    }
    let pixels = &data[i..];

    let mut mat = [[[0u8; 3]; MATRIX_COLS]; MATRIX_ROWS];
    for r in 0..MATRIX_ROWS {
        let y0 = (r * h) / MATRIX_ROWS;
        let y1 = (((r + 1) * h) / MATRIX_ROWS).max(y0 + 1).min(h);
        for c in 0..MATRIX_COLS {
            let x0 = (c * w) / MATRIX_COLS;
            let x1 = (((c + 1) * w) / MATRIX_COLS).max(x0 + 1).min(w);
            let mut sr = 0u64;
            let mut sg = 0u64;
            let mut sb = 0u64;
            let mut count = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = (y * w + x) * 3;
                    sr += pixels[idx] as u64;
                    sg += pixels[idx + 1] as u64;
                    sb += pixels[idx + 2] as u64;
                    count += 1;
                }
            }
            if count > 0 {
                mat[r][c] = boost_ambient_rgb(
                    (sr / count) as u8,
                    (sg / count) as u8,
                    (sb / count) as u8,
                );
            }
        }
    }
    Some(mat)
}

fn boost_ambient_rgb(r: u8, g: u8, b: u8) -> [u8; 3] {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    if max < 0.02 {
        return [0, 0, 0];
    }
    let avg = (rf + gf + bf) / 3.0;
    let sat_boost = 1.45;
    let nr = (avg + (rf - avg) * sat_boost).clamp(0.0, 1.0);
    let ng = (avg + (gf - avg) * sat_boost).clamp(0.0, 1.0);
    let nb = (avg + (bf - avg) * sat_boost).clamp(0.0, 1.0);
    let scale = (max.powf(0.82)) / max.max(0.001);
    [
        (nr * scale * 255.0).round().clamp(0.0, 255.0) as u8,
        (ng * scale * 255.0).round().clamp(0.0, 255.0) as u8,
        (nb * scale * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

// ============================================================================
// AUDIO METER — PipeWire/PulseAudio Monitor Peak Reader (Parks at 0% CPU when inactive!)
// ============================================================================

static AUDIO_PEAK_BITS: AtomicU32 = AtomicU32::new(0);
static AUDIO_HOLD_BITS: AtomicU32 = AtomicU32::new(0);
static AUDIO_THREAD_STARTED: OnceLock<()> = OnceLock::new();

/// Returns `(smoothed_level, peak_hold)` in `[0.0 ..= 1.0]` from PipeWire/PulseAudio default monitor.
pub fn get_live_audio_levels() -> (f32, f32) {
    set_audio_meter_active(true);
    AUDIO_THREAD_STARTED.get_or_init(|| {
        std::thread::spawn(|| {
            audio_meter_worker();
        });
    });
    let lvl = f32::from_bits(AUDIO_PEAK_BITS.load(Ordering::Relaxed));
    let hold = f32::from_bits(AUDIO_HOLD_BITS.load(Ordering::Relaxed));
    (lvl, hold)
}

fn audio_meter_worker() {
    let mut smoothed = 0.0_f32;
    let mut peak_hold = 0.0_f32;
    // 512 mono f32 samples at 16 kHz = 32 ms per chunk (~31 Hz)
    let mut buf = [0u8; 512 * 4];

    loop {
        // Park thread at 0.00% CPU whenever AudioMeter effect is not active!
        if !AUDIO_METER_ACTIVE.load(Ordering::Relaxed) {
            smoothed = 0.0;
            peak_hold = 0.0;
            let (mtx, cvar) = AUDIO_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
            if let Ok(mut active) = mtx.lock() {
                while !*active && !AUDIO_METER_ACTIVE.load(Ordering::Relaxed) {
                    active = match cvar.wait(active) {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                }
            }
            continue;
        }

        let child = Command::new("parec")
            .args([
                "--format=float32le",
                "--rate=16000",
                "--channels=1",
                "--latency-msec=25",
                "-d",
                "@DEFAULT_MONITOR@",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();

        let Ok(mut proc) = child else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };

        if let Some(mut stdout) = proc.stdout.take() {
            while AUDIO_METER_ACTIVE.load(Ordering::Relaxed) {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                let mut raw_peak = 0.0_f32;
                for chunk in buf.chunks_exact(4) {
                    let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]).abs();
                    if s > raw_peak && s.is_finite() {
                        raw_peak = s;
                    }
                }

                let boosted = raw_peak.clamp(0.0, 1.0).powf(0.62);
                if boosted > smoothed {
                    smoothed += (boosted - smoothed) * 0.65;
                } else {
                    smoothed += (boosted - smoothed) * 0.22;
                }

                if smoothed >= peak_hold {
                    peak_hold = smoothed;
                } else {
                    peak_hold = (peak_hold - 0.018).max(smoothed);
                }

                let was_silent = f32::from_bits(AUDIO_PEAK_BITS.load(Ordering::Relaxed)) <= 0.005
                    && f32::from_bits(AUDIO_HOLD_BITS.load(Ordering::Relaxed)) <= 0.01;
                AUDIO_PEAK_BITS.store(smoothed.to_bits(), Ordering::Relaxed);
                AUDIO_HOLD_BITS.store(peak_hold.to_bits(), Ordering::Relaxed);
                if was_silent && smoothed > 0.01 {
                    crate::power_monitor::wake_engine();
                }
            }
        }

        let _ = proc.kill();
        let _ = proc.wait();
    }
}
