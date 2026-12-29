use eframe::egui;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Live Material 3 palette loaded from `~/.local/state/quickshell/user/generated/colors.json`
/// (Matugen / `illogical-impulse` dotfiles).
#[derive(Debug, Clone, Copy)]
pub struct DotfilesPalette {
    pub background: egui::Color32,
    pub surface_lowest: egui::Color32,
    pub surface_low: egui::Color32,
    pub surface: egui::Color32,
    pub surface_high: egui::Color32,
    pub surface_highest: egui::Color32,
    pub on_surface: egui::Color32,
    pub on_surface_variant: egui::Color32,
    pub primary: egui::Color32,
    pub on_primary: egui::Color32,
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
            surface_lowest: egui::Color32::from_rgb(0x0e, 0x0e, 0x0e),
            surface_low: egui::Color32::from_rgb(0x1b, 0x1b, 0x1b),
            surface: egui::Color32::from_rgb(0x20, 0x20, 0x20),
            surface_high: egui::Color32::from_rgb(0x2a, 0x2a, 0x2a),
            surface_highest: egui::Color32::from_rgb(0x35, 0x35, 0x35),
            on_surface: egui::Color32::from_rgb(0xe4, 0xe2, 0xe2),
            on_surface_variant: egui::Color32::from_rgb(0xc6, 0xc6, 0xc6),
            primary: egui::Color32::from_rgb(0xff, 0xff, 0xff),
            on_primary: egui::Color32::from_rgb(0x18, 0x18, 0x18),
            primary_container: egui::Color32::from_rgb(0xd8, 0xd8, 0xd8),
            on_primary_container: egui::Color32::from_rgb(0x11, 0x11, 0x11),
            secondary: egui::Color32::from_rgb(0xc6, 0xc6, 0xc6),
            secondary_container: egui::Color32::from_rgb(0x3d, 0x3d, 0x3d),
            on_secondary_container: egui::Color32::from_rgb(0xe6, 0xe6, 0xe6),
            outline: egui::Color32::from_rgb(0x8e, 0x8e, 0x8e),
            outline_variant: egui::Color32::from_rgb(0x38, 0x38, 0x38),
            error: egui::Color32::from_rgb(0xff, 0xb4, 0xab),
            error_container: egui::Color32::from_rgb(0x93, 0x00, 0x0a),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct MatugenColors {
    background: Option<String>,
    surface_container_lowest: Option<String>,
    surface_container_low: Option<String>,
    surface_container: Option<String>,
    surface_container_high: Option<String>,
    surface_container_highest: Option<String>,
    on_surface: Option<String>,
    on_surface_variant: Option<String>,
    primary: Option<String>,
    on_primary: Option<String>,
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

pub fn blend(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    egui::Color32::from_rgb(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
    )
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
        surface_lowest: pick(c.surface_container_lowest, def.surface_lowest),
        surface_low: pick(c.surface_container_low, def.surface_low),
        surface: pick(c.surface_container, def.surface),
        surface_high: pick(c.surface_container_high, def.surface_high),
        surface_highest: pick(c.surface_container_highest, def.surface_highest),
        on_surface: pick(c.on_surface, def.on_surface),
        on_surface_variant: pick(c.on_surface_variant, def.on_surface_variant),
        primary: pick(c.primary, def.primary),
        on_primary: pick(c.on_primary, def.on_primary),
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

/// Returns the live Material 3 palette (refreshed every 3 seconds if wallpaper/Matugen changes).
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

/// Loads `Google Sans Flex` / `Fira Sans` / `Noto Sans` + `JetBrainsMono Nerd Font` icons
/// from the system so typography and vector icons match Quickshell `illogical-impulse` 1:1.
pub fn install_dotfiles_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let mut ui_candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let h = PathBuf::from(home);
        ui_candidates.push(h.join(
            ".local/share/fonts/illogical-impulse-google-sans-flex/GoogleSansFlex-VariableFont_GRAD,ROND,opsz,slnt,wdth,wght.ttf",
        ));
    }
    ui_candidates.extend([
        PathBuf::from("/usr/share/fonts/Fira_Sans/FiraSans-Medium.ttf"),
        PathBuf::from("/usr/share/fonts/noto/NotoSans-Medium.ttf"),
        PathBuf::from("/usr/share/fonts/noto/NotoSans-Regular.ttf"),
    ]);

    for path in ui_candidates {
        if Path::new(&path).exists() {
            if let Ok(bytes) = fs::read(&path) {
                fonts
                    .font_data
                    .insert("dotfiles_sans".to_owned(), egui::FontData::from_owned(bytes));
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    fam.insert(0, "dotfiles_sans".to_owned());
                }
                break;
            }
        }
    }

    let nerd_candidates = [
        "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf",
        "/usr/share/fonts/TTF/JetBrainsMonoNLNerdFont-Regular.ttf",
        "/usr/share/fonts/FiraCode/FiraCodeNerdFont-Regular.ttf",
        "/usr/share/fonts/TTF/FiraCodeNerdFont-Regular.ttf",
    ];
    for path in nerd_candidates {
        if Path::new(path).exists() {
            if let Ok(bytes) = fs::read(path) {
                fonts
                    .font_data
                    .insert("dotfiles_nerd".to_owned(), egui::FontData::from_owned(bytes));
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    let insert_idx = fam.len().min(1);
                    fam.insert(insert_idx, "dotfiles_nerd".to_owned());
                }
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                    fam.insert(0, "dotfiles_nerd".to_owned());
                }
                break;
            }
        }
    }

    ctx.set_fonts(fonts);
}

/// Applies the live Matugen / Quickshell `ii` Material 3 Expressive theme to `egui`.
pub fn apply_dotfiles_theme(ctx: &egui::Context) {
    let p = palette();
    let mut visuals = egui::Visuals::dark();

    visuals.window_fill = p.background;
    visuals.panel_fill = p.background;
    visuals.faint_bg_color = p.surface_low;
    visuals.extreme_bg_color = p.surface_lowest;
    visuals.override_text_color = Some(p.on_surface);

    // Borderless soft Material 3 widgets
    visuals.widgets.noninteractive.bg_fill = p.surface_low;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface_low;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.on_surface_variant);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(14.0);

    visuals.widgets.inactive.bg_fill = p.surface_high;
    visuals.widgets.inactive.weak_bg_fill = p.surface_high;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.on_surface);
    visuals.widgets.inactive.rounding = egui::Rounding::same(14.0);

    visuals.widgets.hovered.bg_fill = p.surface_highest;
    visuals.widgets.hovered.weak_bg_fill = p.surface_highest;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.on_surface);
    visuals.widgets.hovered.rounding = egui::Rounding::same(14.0);

    visuals.widgets.active.bg_fill = p.primary;
    visuals.widgets.active.weak_bg_fill = p.primary;
    visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, p.on_primary);
    visuals.widgets.active.rounding = egui::Rounding::same(14.0);

    visuals.selection.bg_fill = p.primary;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, p.on_primary);
    visuals.window_rounding = egui::Rounding::same(20.0);
    visuals.popup_shadow = egui::epaint::Shadow::NONE;

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.visuals = visuals;
    ctx.set_style(style);
}

// ============================================================================
// Quickshell `illogical-impulse` / Material 3 Expressive Custom UI Components
// ============================================================================

/// Borderless Material 3 surface card (`18px` rounding, soft `surface_low` fill).
pub fn m3_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let p = palette();
    egui::Frame::none()
        .fill(p.surface_low)
        .rounding(egui::Rounding::same(18.0))
        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
        .show(ui, add_contents);
}

/// Circular `32x32` icon action button (Quickshell top-right header style).
pub fn m3_icon_circle(
    ui: &mut egui::Ui,
    icon: &str,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let p = palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
    let bg = if active {
        if resp.hovered() {
            blend(p.primary, p.surface_highest, 0.15)
        } else {
            p.primary
        }
    } else if resp.hovered() {
        p.surface_highest
    } else {
        p.surface_high
    };
    let fg = if active { p.on_primary } else { p.on_surface };

    ui.painter().circle_filled(rect.center(), 16.0, bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(14.5),
        fg,
    );
    resp.on_hover_text(tooltip)
}

/// Small stadium action chip (`Tune`, `Studio`, `Fn ?`) for card headers.
pub fn m3_header_chip(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let p = palette();
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        egui::FontId::proportional(11.5),
        p.on_surface,
    );
    let w = (galley.size().x + 20.0).max(52.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 25.0), egui::Sense::click());

    let (bg, fg) = if active {
        (p.primary, p.on_primary)
    } else if resp.hovered() {
        (p.surface_highest, p.on_surface)
    } else {
        (p.surface_high, p.on_surface_variant)
    };

    ui.painter().rect_filled(rect, 12.5, bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(11.5),
        fg,
    );
    resp
}

/// Quickshell `ii` Quick Settings Tile (stadium pill when active, soft rounded rectangle when inactive,
/// circular icon badge on the left + Title & Subtitle on the right).
pub fn m3_quick_tile(
    ui: &mut egui::Ui,
    icon: &str,
    title: &str,
    subtitle: &str,
    active: bool,
    enabled: bool,
    width: f32,
) -> egui::Response {
    let p = palette();
    let h = 54.0_f32;
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width.max(80.0), h),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );

    let rounding = if active { 27.0 } else { 18.0 };
    let (bg, icon_bg, icon_fg, title_fg, sub_fg) = if !enabled {
        (
            p.surface_low,
            p.surface,
            p.outline,
            p.outline,
            p.outline_variant,
        )
    } else if active {
        let base = if resp.hovered() {
            blend(p.primary, p.surface_high, 0.12)
        } else {
            p.primary
        };
        (
            base,
            blend(p.on_primary, p.primary, 0.86),
            p.on_primary,
            p.on_primary,
            blend(p.on_primary, p.primary, 0.28),
        )
    } else if resp.hovered() {
        (
            p.surface_highest,
            p.surface_high,
            p.on_surface,
            p.on_surface,
            p.on_surface_variant,
        )
    } else {
        (
            p.surface,
            p.surface_high,
            p.on_surface,
            p.on_surface,
            p.outline,
        )
    };

    let painter = ui.painter();
    painter.rect_filled(rect, rounding, bg);

    // Left circular icon badge
    let icon_center = egui::pos2(rect.left() + 26.0, rect.center().y);
    painter.circle_filled(icon_center, 15.0, icon_bg);
    painter.text(
        icon_center,
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(15.0),
        icon_fg,
    );

    // Two-line Title + Subtitle
    let text_x = rect.left() + 49.0;
    painter.text(
        egui::pos2(text_x, rect.center().y - 7.5),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.0),
        title_fg,
    );
    painter.text(
        egui::pos2(text_x, rect.center().y + 8.5),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(10.8),
        sub_fg,
    );

    resp
}

/// Recessed Material 3 segmented stadium selector (`Silent | Balanced | Custom`, etc.).
/// Returns `Some(clicked_index)` when a segment is clicked.
pub fn m3_segmented_bar(
    ui: &mut egui::Ui,
    id_salt: &str,
    items: &[(&str, bool)], // (label, enabled)
    active_idx: usize,
    height: f32,
) -> Option<usize> {
    let p = palette();
    let total_w = ui.available_width().max(120.0);
    let (track_rect, _) = ui.allocate_exact_size(egui::vec2(total_w, height), egui::Sense::hover());

    let painter = ui.painter();
    painter.rect_filled(track_rect, height * 0.5, p.surface);

    let pad = 3.0_f32;
    let inner = track_rect.shrink(pad);
    let n = items.len().max(1) as f32;
    let gap = 3.0_f32;
    let seg_w = (inner.width() - gap * (n - 1.0)) / n;

    let mut clicked = None;
    for (idx, &(label, enabled)) in items.iter().enumerate() {
        let x0 = inner.left() + idx as f32 * (seg_w + gap);
        let seg_rect = egui::Rect::from_min_size(egui::pos2(x0, inner.top()), egui::vec2(seg_w, inner.height()));
        let id = ui.make_persistent_id(("m3_seg", id_salt, idx));
        let resp = ui.interact(
            seg_rect,
            id,
            if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );

        let is_active = idx == active_idx;
        let seg_round = inner.height() * 0.5;
        if is_active {
            let fill = if resp.hovered() && enabled {
                blend(p.primary, p.surface_high, 0.1)
            } else {
                p.primary
            };
            painter.rect_filled(seg_rect, seg_round, fill);
        } else if resp.hovered() && enabled {
            painter.rect_filled(seg_rect, seg_round, p.surface_highest);
        }

        let fg = if !enabled {
            p.outline_variant
        } else if is_active {
            p.on_primary
        } else if resp.hovered() {
            p.on_surface
        } else {
            p.on_surface_variant
        };

        painter.text(
            seg_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.2),
            fg,
        );

        if enabled && resp.clicked() {
            clicked = Some(idx);
        }
    }

    clicked
}

/// Live mini fan RPM gauge pill with subtle proportional fill bar.
pub fn m3_fan_gauge(ui: &mut egui::Ui, label: &str, rpm: Option<u16>, width: f32) {
    let p = palette();
    let h = 36.0_f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width.max(80.0), h), egui::Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, 12.0, p.surface);

    let val = rpm.unwrap_or(0);
    let frac = (val as f32 / 5400.0).clamp(0.0, 1.0);
    if frac > 0.01 {
        let fill_w = (rect.width() * frac).max(16.0);
        let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        painter.rect_filled(fill_rect, 12.0, blend(p.surface, p.primary, 0.14));
    }

    painter.text(
        egui::pos2(rect.left() + 11.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("󰈐  {label}"),
        egui::FontId::proportional(11.5),
        p.on_surface_variant,
    );
    painter.text(
        egui::pos2(rect.right() - 11.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{val} RPM"),
        egui::FontId::proportional(12.0),
        if val > 0 { p.on_surface } else { p.outline },
    );
}

/// Material 3 Expressive thick stadium slider (Quickshell brightness / volume slider style!).
/// Returns `(changed_live, drag_released)`.
pub fn m3_expressive_slider(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: &str,
    label: &str,
    value_text: &str,
    norm: &mut f32, // 0.0 ..= 1.0
    height: f32,
) -> (bool, bool) {
    let p = palette();
    let w = ui.available_width().max(140.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::hover());
    let id = ui.make_persistent_id(id_salt);
    let resp = ui.interact(rect, id, egui::Sense::click_and_drag());

    let mut changed = false;
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let next = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            if (next - *norm).abs() > 0.001 {
                *norm = next;
                changed = true;
            }
        }
    }
    let released = resp.drag_stopped();

    let painter = ui.painter();
    let r = height * 0.5;
    painter.rect_filled(rect, r, p.surface_high);

    let frac = norm.clamp(0.0, 1.0);
    if frac > 0.005 {
        let fill_w = (rect.width() * frac).max(height);
        let fill_rect =
            egui::Rect::from_min_size(rect.min, egui::vec2(fill_w.min(rect.width()), height));
        let fill_col = if resp.hovered() || resp.dragged() {
            blend(p.primary, p.surface_high, 0.08)
        } else {
            p.primary
        };
        painter.rect_filled(fill_rect, r, fill_col);
    }

    // Contrast-aware text overlaid cleanly inside left & right ends of the stadium track
    let left_on_fill = frac > 0.34;
    let right_on_fill = frac > 0.86;
    let left_fg = if left_on_fill {
        p.on_primary
    } else {
        p.on_surface
    };
    let right_fg = if right_on_fill {
        p.on_primary
    } else {
        p.on_surface
    };

    painter.text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{icon}  {label}"),
        egui::FontId::proportional(12.2),
        left_fg,
    );
    painter.text(
        egui::pos2(rect.right() - 14.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        value_text,
        egui::FontId::proportional(12.2),
        right_fg,
    );

    (changed, released)
}
