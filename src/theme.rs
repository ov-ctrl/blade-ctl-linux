use eframe::egui;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Live Material You palette loaded from `~/.local/state/quickshell/user/generated/colors.json`
/// (Matugen / `illogical-impulse` dotfiles).
#[derive(Debug, Clone, Copy)]
pub struct DotfilesPalette {
    pub background: egui::Color32,
    pub surface_low: egui::Color32,
    pub surface: egui::Color32,
    pub surface_high: egui::Color32,
    pub surface_highest: egui::Color32,
    pub on_surface: egui::Color32,
    pub on_surface_variant: egui::Color32,
    pub primary: egui::Color32,
    pub primary_container: egui::Color32,
    pub on_primary_container: egui::Color32,
    pub secondary: egui::Color32,
    pub secondary_container: egui::Color32,
    pub on_secondary_container: egui::Color32,
    pub outline: egui::Color32,
    pub outline_variant: egui::Color32,
    pub error: egui::Color32,
    pub error_container: egui::Color32,
}

impl Default for DotfilesPalette {
    fn default() -> Self {
        Self {
            background: egui::Color32::from_rgb(0x13, 0x13, 0x13),
            surface_low: egui::Color32::from_rgb(0x1b, 0x1b, 0x1b),
            surface: egui::Color32::from_rgb(0x1f, 0x1f, 0x1f),
            surface_high: egui::Color32::from_rgb(0x2a, 0x2a, 0x2a),
            surface_highest: egui::Color32::from_rgb(0x35, 0x35, 0x35),
            on_surface: egui::Color32::from_rgb(0xe2, 0xe2, 0xe2),
            on_surface_variant: egui::Color32::from_rgb(0xc6, 0xc6, 0xc6),
            primary: egui::Color32::from_rgb(0xff, 0xff, 0xff),
            primary_container: egui::Color32::from_rgb(0xd4, 0xd4, 0xd4),
            on_primary_container: egui::Color32::from_rgb(0x00, 0x00, 0x00),
            secondary: egui::Color32::from_rgb(0xc6, 0xc6, 0xc6),
            secondary_container: egui::Color32::from_rgb(0x47, 0x47, 0x47),
            on_secondary_container: egui::Color32::from_rgb(0xe2, 0xe2, 0xe2),
            outline: egui::Color32::from_rgb(0x91, 0x91, 0x91),
            outline_variant: egui::Color32::from_rgb(0x47, 0x47, 0x47),
            error: egui::Color32::from_rgb(0xff, 0xb4, 0xab),
            error_container: egui::Color32::from_rgb(0x93, 0x00, 0x0a),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct MatugenColors {
    background: Option<String>,
    surface_container_low: Option<String>,
    surface_container: Option<String>,
    surface_container_high: Option<String>,
    surface_container_highest: Option<String>,
    on_surface: Option<String>,
    on_surface_variant: Option<String>,
    primary: Option<String>,
    primary_container: Option<String>,
    on_primary_container: Option<String>,
    secondary: Option<String>,
    secondary_container: Option<String>,
    on_secondary_container: Option<String>,
    outline: Option<String>,
    outline_variant: Option<String>,
    error: Option<String>,
    error_container: Option<String>,
}

fn parse_hex(s: &str) -> Option<egui::Color32> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(egui::Color32::from_rgb(r, g, b))
}

fn matugen_colors_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/state/quickshell/user/generated/colors.json"))
}

fn load_palette_from_disk() -> DotfilesPalette {
    let def = DotfilesPalette::default();
    let Some(path) = matugen_colors_path() else {
        return def;
    };
    let Ok(txt) = fs::read_to_string(path) else {
        return def;
    };
    let Ok(c) = serde_json::from_str::<MatugenColors>(&txt) else {
        return def;
    };
    let pick = |opt: Option<String>, fallback: egui::Color32| {
        opt.as_deref().and_then(parse_hex).unwrap_or(fallback)
    };
    DotfilesPalette {
        background: pick(c.background, def.background),
        surface_low: pick(c.surface_container_low, def.surface_low),
        surface: pick(c.surface_container, def.surface),
        surface_high: pick(c.surface_container_high, def.surface_high),
        surface_highest: pick(c.surface_container_highest, def.surface_highest),
        on_surface: pick(c.on_surface, def.on_surface),
        on_surface_variant: pick(c.on_surface_variant, def.on_surface_variant),
        primary: pick(c.primary, def.primary),
        primary_container: pick(c.primary_container, def.primary_container),
        on_primary_container: pick(c.on_primary_container, def.on_primary_container),
        secondary: pick(c.secondary, def.secondary),
        secondary_container: pick(c.secondary_container, def.secondary_container),
        on_secondary_container: pick(c.on_secondary_container, def.on_secondary_container),
        outline: pick(c.outline, def.outline),
        outline_variant: pick(c.outline_variant, def.outline_variant),
        error: pick(c.error, def.error),
        error_container: pick(c.error_container, def.error_container),
    }
}

static PALETTE_CACHE: Mutex<Option<(Instant, DotfilesPalette)>> = Mutex::new(None);

/// Returns the live Material You palette (refreshed automatically every 3 seconds if wallpaper/Matugen changes).
pub fn palette() -> DotfilesPalette {
    if let Ok(mut guard) = PALETTE_CACHE.lock() {
        if let Some((ts, pal)) = *guard {
            if ts.elapsed() < Duration::from_secs(3) {
                return pal;
            }
        }
        let fresh = load_palette_from_disk();
        *guard = Some((Instant::now(), fresh));
        return fresh;
    }
    load_palette_from_disk()
}

/// Applies the live Matugen / Quickshell `ii` Material You theme to `egui`.
pub fn apply_dotfiles_theme(ctx: &egui::Context) {
    let p = palette();
    let mut visuals = egui::Visuals::dark();

    visuals.window_fill = p.background;
    visuals.panel_fill = p.background;
    visuals.faint_bg_color = p.surface_low;
    visuals.extreme_bg_color = p.surface_low;
    visuals.override_text_color = Some(p.on_surface);

    visuals.widgets.noninteractive.bg_fill = p.surface_low;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface_low;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.outline_variant);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.on_surface_variant);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(10.0);

    visuals.widgets.inactive.bg_fill = p.surface_high;
    visuals.widgets.inactive.weak_bg_fill = p.surface_high;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.outline_variant);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.on_surface);
    visuals.widgets.inactive.rounding = egui::Rounding::same(10.0);

    visuals.widgets.hovered.bg_fill = p.surface_highest;
    visuals.widgets.hovered.weak_bg_fill = p.surface_highest;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.outline);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.on_surface);
    visuals.widgets.hovered.rounding = egui::Rounding::same(10.0);

    visuals.widgets.active.bg_fill = p.primary_container;
    visuals.widgets.active.weak_bg_fill = p.primary_container;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, p.primary);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, p.on_primary_container);
    visuals.widgets.active.rounding = egui::Rounding::same(10.0);

    visuals.selection.bg_fill = p.primary_container;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, p.primary);
    visuals.window_rounding = egui::Rounding::same(16.0);

    ctx.set_visuals(visuals);
}
