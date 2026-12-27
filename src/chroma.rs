use crate::protocol::{LightingEffect, MATRIX_COLS, MATRIX_ROWS};
use eframe::egui;
use serde::{Deserialize, Serialize};

/// Exact key definition mapped to Razer Blade 15 (PID 670 / 0x029E) hardware LED matrix (DevicePos)
/// extracted directly from Razer Synapse 4's DeviceManifest_670_0.json (ledConfig_0_1).
#[derive(Debug, Clone, Copy)]
pub struct KeyDef {
    pub label: &'static str,
    pub dev_row: usize,
    pub dev_col: usize,
    pub visual_row: usize,
    pub width_units: f32,
    pub group: KeyGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyGroup {
    Function,
    Number,
    Wasd,
    Letter,
    Arrow,
    Modifier,
    Other,
}

/// All 80 physical keys on Razer Blade 15 (RZ09-0485) with exact DevicePos (row, col)
pub const BLADE_15_KEYS: &[KeyDef] = &[
    // Row 0 (Function row: 15 keys, total width = 15.5u)
    KeyDef { label: "Esc", dev_row: 0, dev_col: 1, visual_row: 0, width_units: 1.25, group: KeyGroup::Other },
    KeyDef { label: "F1",  dev_row: 0, dev_col: 2, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F2",  dev_row: 0, dev_col: 3, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F3",  dev_row: 0, dev_col: 4, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F4",  dev_row: 0, dev_col: 5, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F5",  dev_row: 0, dev_col: 6, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F6",  dev_row: 0, dev_col: 7, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F7",  dev_row: 0, dev_col: 8, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F8",  dev_row: 0, dev_col: 9, visual_row: 0, width_units: 1.0,  group: KeyGroup::Function },
    KeyDef { label: "F9",  dev_row: 0, dev_col: 10, visual_row: 0, width_units: 1.0, group: KeyGroup::Function },
    KeyDef { label: "F10", dev_row: 0, dev_col: 11, visual_row: 0, width_units: 1.0, group: KeyGroup::Function },
    KeyDef { label: "F11", dev_row: 0, dev_col: 12, visual_row: 0, width_units: 1.0, group: KeyGroup::Function },
    KeyDef { label: "F12", dev_row: 0, dev_col: 13, visual_row: 0, width_units: 1.0, group: KeyGroup::Function },
    KeyDef { label: "Del", dev_row: 0, dev_col: 14, visual_row: 0, width_units: 1.1, group: KeyGroup::Other },
    KeyDef { label: "Pwr", dev_row: 0, dev_col: 15, visual_row: 0, width_units: 1.15, group: KeyGroup::Other },

    // Row 1 (Number row: 14 keys, total width = 15.5u)
    KeyDef { label: "`",    dev_row: 1, dev_col: 1,  visual_row: 1, width_units: 1.0, group: KeyGroup::Other },
    KeyDef { label: "1",    dev_row: 1, dev_col: 2,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "2",    dev_row: 1, dev_col: 3,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "3",    dev_row: 1, dev_col: 4,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "4",    dev_row: 1, dev_col: 5,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "5",    dev_row: 1, dev_col: 6,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "6",    dev_row: 1, dev_col: 7,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "7",    dev_row: 1, dev_col: 8,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "8",    dev_row: 1, dev_col: 9,  visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "9",    dev_row: 1, dev_col: 10, visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "0",    dev_row: 1, dev_col: 11, visual_row: 1, width_units: 1.0, group: KeyGroup::Number },
    KeyDef { label: "-",    dev_row: 1, dev_col: 12, visual_row: 1, width_units: 1.0, group: KeyGroup::Other },
    KeyDef { label: "=",    dev_row: 1, dev_col: 13, visual_row: 1, width_units: 1.0, group: KeyGroup::Other },
    KeyDef { label: "Bksp", dev_row: 1, dev_col: 15, visual_row: 1, width_units: 2.5, group: KeyGroup::Modifier },

    // Row 2 (QWERTY row: 14 keys, total width = 15.5u)
    KeyDef { label: "Tab", dev_row: 2, dev_col: 1,  visual_row: 2, width_units: 1.5, group: KeyGroup::Modifier },
    KeyDef { label: "Q",   dev_row: 2, dev_col: 2,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "W",   dev_row: 2, dev_col: 3,  visual_row: 2, width_units: 1.0, group: KeyGroup::Wasd },
    KeyDef { label: "E",   dev_row: 2, dev_col: 4,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "R",   dev_row: 2, dev_col: 5,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "T",   dev_row: 2, dev_col: 6,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "Y",   dev_row: 2, dev_col: 7,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "U",   dev_row: 2, dev_col: 8,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "I",   dev_row: 2, dev_col: 9,  visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "O",   dev_row: 2, dev_col: 10, visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "P",   dev_row: 2, dev_col: 11, visual_row: 2, width_units: 1.0, group: KeyGroup::Letter },
    KeyDef { label: "[",   dev_row: 2, dev_col: 12, visual_row: 2, width_units: 1.0, group: KeyGroup::Other },
    KeyDef { label: "]",   dev_row: 2, dev_col: 13, visual_row: 2, width_units: 1.0, group: KeyGroup::Other },
    KeyDef { label: "\\",  dev_row: 2, dev_col: 15, visual_row: 2, width_units: 2.0, group: KeyGroup::Other },

    // Row 3 (ASDF row: 13 keys, total width = 15.5u)
    KeyDef { label: "Caps",  dev_row: 3, dev_col: 1,  visual_row: 3, width_units: 1.75, group: KeyGroup::Modifier },
    KeyDef { label: "A",     dev_row: 3, dev_col: 2,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Wasd },
    KeyDef { label: "S",     dev_row: 3, dev_col: 3,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Wasd },
    KeyDef { label: "D",     dev_row: 3, dev_col: 4,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Wasd },
    KeyDef { label: "F",     dev_row: 3, dev_col: 5,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "G",     dev_row: 3, dev_col: 6,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "H",     dev_row: 3, dev_col: 7,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "J",     dev_row: 3, dev_col: 8,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "K",     dev_row: 3, dev_col: 9,  visual_row: 3, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "L",     dev_row: 3, dev_col: 10, visual_row: 3, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: ";",     dev_row: 3, dev_col: 11, visual_row: 3, width_units: 1.0,  group: KeyGroup::Other },
    KeyDef { label: "'",     dev_row: 3, dev_col: 12, visual_row: 3, width_units: 1.0,  group: KeyGroup::Other },
    KeyDef { label: "Enter", dev_row: 3, dev_col: 15, visual_row: 3, width_units: 2.75, group: KeyGroup::Modifier },

    // Row 4 (ZXCV row: 12 keys, total width = 15.5u)
    KeyDef { label: "LShift", dev_row: 4, dev_col: 1,  visual_row: 4, width_units: 2.25, group: KeyGroup::Modifier },
    KeyDef { label: "Z",      dev_row: 4, dev_col: 3,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "X",      dev_row: 4, dev_col: 4,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "C",      dev_row: 4, dev_col: 5,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "V",      dev_row: 4, dev_col: 6,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "B",      dev_row: 4, dev_col: 7,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "N",      dev_row: 4, dev_col: 8,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: "M",      dev_row: 4, dev_col: 9,  visual_row: 4, width_units: 1.0,  group: KeyGroup::Letter },
    KeyDef { label: ",",      dev_row: 4, dev_col: 10, visual_row: 4, width_units: 1.0,  group: KeyGroup::Other },
    KeyDef { label: ".",      dev_row: 4, dev_col: 11, visual_row: 4, width_units: 1.0,  group: KeyGroup::Other },
    KeyDef { label: "/",      dev_row: 4, dev_col: 12, visual_row: 4, width_units: 1.0,  group: KeyGroup::Other },
    KeyDef { label: "RShift", dev_row: 4, dev_col: 15, visual_row: 4, width_units: 3.25, group: KeyGroup::Modifier },

    // Row 5 (Bottom row: 11 columns, total width = 15.5u; Up/Down arrows are stacked in col 1.0u)
    KeyDef { label: "LCtrl", dev_row: 5, dev_col: 1,  visual_row: 5, width_units: 1.25, group: KeyGroup::Modifier },
    KeyDef { label: "Fn",    dev_row: 5, dev_col: 2,  visual_row: 5, width_units: 1.0,  group: KeyGroup::Modifier },
    KeyDef { label: "Win",   dev_row: 5, dev_col: 3,  visual_row: 5, width_units: 1.0,  group: KeyGroup::Modifier },
    KeyDef { label: "LAlt",  dev_row: 5, dev_col: 5,  visual_row: 5, width_units: 1.25, group: KeyGroup::Modifier },
    KeyDef { label: "Space", dev_row: 5, dev_col: 6,  visual_row: 5, width_units: 5.0,  group: KeyGroup::Other },
    KeyDef { label: "RAlt",  dev_row: 5, dev_col: 9,  visual_row: 5, width_units: 1.0,  group: KeyGroup::Modifier },
    KeyDef { label: "Fn",    dev_row: 5, dev_col: 10, visual_row: 5, width_units: 1.0,  group: KeyGroup::Modifier },
    KeyDef { label: "RCtrl", dev_row: 5, dev_col: 11, visual_row: 5, width_units: 1.0,  group: KeyGroup::Modifier },
    KeyDef { label: "←",     dev_row: 5, dev_col: 12, visual_row: 5, width_units: 1.0,  group: KeyGroup::Arrow },
    KeyDef { label: "↑",     dev_row: 5, dev_col: 13, visual_row: 5, width_units: 1.0,  group: KeyGroup::Arrow },
    KeyDef { label: "↓",     dev_row: 5, dev_col: 15, visual_row: 5, width_units: 1.0,  group: KeyGroup::Arrow },
    KeyDef { label: "→",     dev_row: 5, dev_col: 14, visual_row: 5, width_units: 1.0,  group: KeyGroup::Arrow },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StudioTool {
    Select,
    Brush,
    Eyedropper,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerEffectType {
    Static,
    GradientHorizontal,
    GradientVertical,
    GradientDiagonal,
    RadialGlow,
    SpectrumMap,
    AnimatedWave,
    AnimatedBreathing,
    AnimatedWheel,
    AnimatedFire,
    AnimatedStarlight,
    AnimatedTidal,
    AnimatedReactive,
    AnimatedRipple,
}

impl LayerEffectType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Static => "Static (Статичний колір)",
            Self::GradientHorizontal => "Horizontal Gradient (Горизонтальний градієнт)",
            Self::GradientVertical => "Vertical Gradient (Вертикальний градієнт)",
            Self::GradientDiagonal => "Diagonal Gradient (Діагональний градієнт)",
            Self::RadialGlow => "Radial Glow (Радіальне світіння)",
            Self::SpectrumMap => "Rainbow Map (Статична веселка)",
            Self::AnimatedWave => "Wave (Анімована хвиля)",
            Self::AnimatedBreathing => "Breathing (Анімоване дихання)",
            Self::AnimatedWheel => "Wheel (Кольорове колесо)",
            Self::AnimatedFire => "Fire (Полум'я)",
            Self::AnimatedStarlight => "Starlight (Зоряне мерехтіння)",
            Self::AnimatedTidal => "Tidal (Океанський приплив)",
            Self::AnimatedReactive => "Reactive (Реакція на натискання)",
            Self::AnimatedRipple => "Ripple (Хвилі від клавіш)",
        }
    }

    pub const ALL: &'static [LayerEffectType] = &[
        LayerEffectType::Static,
        LayerEffectType::GradientHorizontal,
        LayerEffectType::GradientVertical,
        LayerEffectType::GradientDiagonal,
        LayerEffectType::RadialGlow,
        LayerEffectType::SpectrumMap,
        LayerEffectType::AnimatedWave,
        LayerEffectType::AnimatedBreathing,
        LayerEffectType::AnimatedWheel,
        LayerEffectType::AnimatedFire,
        LayerEffectType::AnimatedStarlight,
        LayerEffectType::AnimatedTidal,
        LayerEffectType::AnimatedReactive,
        LayerEffectType::AnimatedRipple,
    ];

    pub fn is_animated(self) -> bool {
        matches!(
            self,
            Self::AnimatedWave
                | Self::AnimatedBreathing
                | Self::AnimatedWheel
                | Self::AnimatedFire
                | Self::AnimatedStarlight
                | Self::AnimatedTidal
                | Self::AnimatedReactive
                | Self::AnimatedRipple
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromaLayer {
    pub name: String,
    pub enabled: bool,
    pub effect: LayerEffectType,
    pub color1: [u8; 3],
    pub color2: [u8; 3],
    pub speed: f32,
    /// 6x16 boolean mask of keys affected by this layer
    pub mask: [[bool; MATRIX_COLS]; MATRIX_ROWS],
}

impl ChromaLayer {
    pub fn new_all(
        name: impl Into<String>,
        effect: LayerEffectType,
        c1: [u8; 3],
        c2: [u8; 3],
    ) -> Self {
        let mut mask = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for k in BLADE_15_KEYS {
            mask[k.dev_row][k.dev_col] = true;
        }
        Self {
            name: name.into(),
            enabled: true,
            effect,
            color1: c1,
            color2: c2,
            speed: 1.5,
            mask,
        }
    }

    pub fn new_from_group(
        name: impl Into<String>,
        group: KeyGroup,
        effect: LayerEffectType,
        c1: [u8; 3],
        c2: [u8; 3],
    ) -> Self {
        let mut mask = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for k in BLADE_15_KEYS {
            if k.group == group {
                mask[k.dev_row][k.dev_col] = true;
            }
        }
        Self {
            name: name.into(),
            enabled: true,
            effect,
            color1: c1,
            color2: c2,
            speed: 1.5,
            mask,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromaProfile {
    pub name: String,
    pub layers: Vec<ChromaLayer>,
    /// Manual per-key paint overrides on top of layers (`Some([r,g,b])` if painted directly)
    pub custom_keys: [[Option<[u8; 3]>; MATRIX_COLS]; MATRIX_ROWS],
}

impl Default for ChromaProfile {
    fn default() -> Self {
        Self::preset_razer_gamer()
    }
}

impl ChromaProfile {
    pub fn preset_razer_gamer() -> Self {
        let bg = ChromaLayer::new_all(
            "Background Gradient",
            LayerEffectType::GradientHorizontal,
            [12, 35, 68],
            [75, 15, 110],
        );
        let fn_row = ChromaLayer::new_from_group(
            "Function Keys (F1-F12)",
            KeyGroup::Function,
            LayerEffectType::Static,
            [0, 200, 255],
            [0, 200, 255],
        );
        let wasd = ChromaLayer::new_from_group(
            "WASD Highlights",
            KeyGroup::Wasd,
            LayerEffectType::Static,
            [68, 214, 44],
            [68, 214, 44],
        );
        let arrows = ChromaLayer::new_from_group(
            "Arrows Highlights",
            KeyGroup::Arrow,
            LayerEffectType::Static,
            [68, 214, 44],
            [68, 214, 44],
        );

        let mut custom_keys = [[None; MATRIX_COLS]; MATRIX_ROWS];
        custom_keys[0][1] = Some([255, 45, 45]); // Esc in red

        Self {
            name: "Razer Pro Gamer".to_string(),
            layers: vec![bg, fn_row, wasd, arrows],
            custom_keys,
        }
    }

    pub fn preset_cyberpunk() -> Self {
        let bg = ChromaLayer::new_all(
            "Cyberpunk Neon",
            LayerEffectType::GradientDiagonal,
            [255, 230, 0],
            [255, 0, 128],
        );
        let wasd = ChromaLayer::new_from_group(
            "Cyan WASD",
            KeyGroup::Wasd,
            LayerEffectType::Static,
            [0, 245, 255],
            [0, 245, 255],
        );
        let arrows = ChromaLayer::new_from_group(
            "Cyan Arrows",
            KeyGroup::Arrow,
            LayerEffectType::Static,
            [0, 245, 255],
            [0, 245, 255],
        );
        Self {
            name: "Cyberpunk 2077".to_string(),
            layers: vec![bg, wasd, arrows],
            custom_keys: [[None; MATRIX_COLS]; MATRIX_ROWS],
        }
    }

    pub fn preset_fire_matrix() -> Self {
        let bg = ChromaLayer::new_all(
            "Lava Glow",
            LayerEffectType::AnimatedFire,
            [255, 200, 0],
            [220, 20, 0],
        );
        Self {
            name: "Fire Matrix".to_string(),
            layers: vec![bg],
            custom_keys: [[None; MATRIX_COLS]; MATRIX_ROWS],
        }
    }

    pub fn preset_vaporwave() -> Self {
        let bg = ChromaLayer::new_all(
            "Miami Sunset",
            LayerEffectType::GradientHorizontal,
            [0, 240, 255],
            [255, 20, 180],
        );
        Self {
            name: "Miami Vaporwave".to_string(),
            layers: vec![bg],
            custom_keys: [[None; MATRIX_COLS]; MATRIX_ROWS],
        }
    }

    pub fn preset_emerald_stealth() -> Self {
        let bg = ChromaLayer::new_all(
            "Dark Emerald Base",
            LayerEffectType::Static,
            [10, 48, 18],
            [10, 48, 18],
        );
        let wasd = ChromaLayer::new_from_group(
            "Bright Razer Green WASD",
            KeyGroup::Wasd,
            LayerEffectType::Static,
            [68, 214, 44],
            [68, 214, 44],
        );
        Self {
            name: "Emerald Stealth".to_string(),
            layers: vec![bg, wasd],
            custom_keys: [[None; MATRIX_COLS]; MATRIX_ROWS],
        }
    }

    pub fn has_animated_layer(&self) -> bool {
        self.layers
            .iter()
            .any(|l| l.enabled && l.effect.is_animated())
    }

    pub fn uses_key_reactive_or_ripple(&self) -> bool {
        self.layers.iter().any(|l| {
            l.enabled
                && matches!(
                    l.effect,
                    LayerEffectType::AnimatedReactive | LayerEffectType::AnimatedRipple
                )
        })
    }

    pub fn has_continuous_animation(&self) -> bool {
        self.layers.iter().any(|l| {
            l.enabled
                && l.effect.is_animated()
                && !matches!(
                    l.effect,
                    LayerEffectType::AnimatedReactive | LayerEffectType::AnimatedRipple
                )
        })
    }

    /// Evaluates all enabled layers bottom-to-top + custom painted keys into a 6x16 RGB matrix.
    pub fn render_matrix(&self, time_secs: f32) -> [[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS] {
        let mut out = [[[0u8; 3]; MATRIX_COLS]; MATRIX_ROWS];
        let ripples = crate::effects_io::active_ripples_snapshot();

        for (layer_idx, layer) in self.layers.iter().enumerate() {
            if !layer.enabled {
                continue;
            }
            let is_overlay_effect = matches!(
                layer.effect,
                LayerEffectType::AnimatedReactive
                    | LayerEffectType::AnimatedRipple
                    | LayerEffectType::AnimatedStarlight
            ) && layer_idx > 0;

            for r in 0..MATRIX_ROWS {
                for c in 0..MATRIX_COLS {
                    if !layer.mask[r][c] {
                        continue;
                    }
                    let rgb = eval_cell_effect(
                        layer.effect,
                        r,
                        c,
                        time_secs,
                        layer.speed,
                        layer.color1,
                        layer.color2,
                        &ripples,
                    );
                    if is_overlay_effect {
                        // Overlay effects add/blend on top of underlying base layers when active
                        out[r][c] = [
                            out[r][c][0].saturating_add(rgb[0]),
                            out[r][c][1].saturating_add(rgb[1]),
                            out[r][c][2].saturating_add(rgb[2]),
                        ];
                    } else {
                        out[r][c] = rgb;
                    }
                }
            }
        }

        for r in 0..MATRIX_ROWS {
            for c in 0..MATRIX_COLS {
                if let Some(rgb) = self.custom_keys[r][c] {
                    out[r][c] = rgb;
                }
            }
        }

        mask_unmapped_leds(&mut out);
        out
    }
}

/// Physical center `(x_units, y_units)` in `[0.0 .. 15.5] x [0.0 .. 6.0]` for any `(dev_row, dev_col)`
/// on Razer Blade 15 (RZ09-0485), accounting for wide keys and stacked `↑` / `↓` arrow keys.
pub fn physical_key_units(row: usize, col: usize) -> (f32, f32) {
    static COORDS: std::sync::OnceLock<[[(f32, f32); MATRIX_COLS]; MATRIX_ROWS]> =
        std::sync::OnceLock::new();
    let table = COORDS.get_or_init(|| {
        let mut t = [[(0.0_f32, 0.0_f32); MATRIX_COLS]; MATRIX_ROWS];
        // Fallback linear defaults for unmapped cells
        for r in 0..MATRIX_ROWS {
            for c in 0..MATRIX_COLS {
                let x = ((c.saturating_sub(1) as f32) / 14.0) * 15.5;
                let y = (r as f32) + 0.5;
                t[r][c] = (x, y);
            }
        }
        // Exact physical layout centers from BLADE_15_KEYS (15.5u x 6 rows)
        for vrow in 0..6 {
            let row_keys: Vec<&KeyDef> =
                BLADE_15_KEYS.iter().filter(|k| k.visual_row == vrow).collect();
            let mut cursor_x = 0.0_f32;
            let mut idx = 0;
            while idx < row_keys.len() {
                let key = row_keys[idx];
                if vrow == 5
                    && key.label == "↑"
                    && idx + 1 < row_keys.len()
                    && row_keys[idx + 1].label == "↓"
                {
                    let k_up = key;
                    let k_dn = row_keys[idx + 1];
                    let cx = cursor_x + k_up.width_units * 0.5;
                    t[k_up.dev_row][k_up.dev_col] = (cx, 5.25);
                    t[k_dn.dev_row][k_dn.dev_col] = (cx, 5.75);
                    cursor_x += k_up.width_units;
                    idx += 2;
                    continue;
                }
                let cx = cursor_x + key.width_units * 0.5;
                let cy = (vrow as f32) + 0.5;
                t[key.dev_row][key.dev_col] = (cx, cy);
                cursor_x += key.width_units;
                idx += 1;
            }
        }
        t
    });
    table[row.min(MATRIX_ROWS - 1)][col.min(MATRIX_COLS - 1)]
}

/// Normalized physical coordinates `(nx, ny)` in `[0.0 ..= 1.0]` across the physical keyboard.
pub fn physical_key_norm(row: usize, col: usize) -> (f32, f32) {
    let (xu, yu) = physical_key_units(row, col);
    (
        (xu / 15.5).clamp(0.0, 1.0),
        ((yu - 0.5) / 5.0).clamp(0.0, 1.0),
    )
}

/// Keeps all unmapped `(row, col)` matrix slots at `[0, 0, 0]`, 1:1 matching Synapse 4's `LedMatrix` wire packets.
fn mask_unmapped_leds(mat: &mut [[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS]) {
    static VALID: std::sync::OnceLock<[[bool; MATRIX_COLS]; MATRIX_ROWS]> =
        std::sync::OnceLock::new();
    let valid = VALID.get_or_init(|| {
        let mut v = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for k in BLADE_15_KEYS {
            v[k.dev_row][k.dev_col] = true;
        }
        v
    });
    for r in 0..MATRIX_ROWS {
        for c in 0..MATRIX_COLS {
            if !valid[r][c] {
                mat[r][c] = [0, 0, 0];
            }
        }
    }
}

/// Returns true if the effect is animated (requires 25 FPS frame updates vs 350ms static keep-alive)
pub fn is_animated_lighting_effect(effect: LightingEffect) -> bool {
    !matches!(effect, LightingEffect::Off | LightingEffect::Static)
}

/// Renders all Quick Effects into the 6x16 RGB matrix (matching Synapse 4 `canSyncQuickEffect: false` on PID 670)
pub fn render_quick_effect_matrix(
    effect: LightingEffect,
    time_secs: f32,
    speed: u8,
    c1: [u8; 3],
    c2: [u8; 3],
) -> [[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS] {
    if effect == LightingEffect::AmbientAwareness {
        let mut mat = crate::effects_io::sample_ambient_matrix();
        mask_unmapped_leds(&mut mat);
        return mat;
    }

    let mut out = [[[0u8; 3]; MATRIX_COLS]; MATRIX_ROWS];
    let spd = match speed.clamp(1, 4) {
        1 => 0.55_f32,
        2 => 1.05_f32,
        3 => 1.55_f32,
        _ => 2.15_f32,
    };

    let ripples = if effect == LightingEffect::Ripple {
        crate::effects_io::active_ripples_snapshot()
    } else {
        Vec::new()
    };

    let (audio_lvl, audio_hold) = if effect == LightingEffect::AudioMeter {
        crate::effects_io::get_live_audio_levels()
    } else {
        (0.0, 0.0)
    };

    for r in 0..MATRIX_ROWS {
        for c in 0..MATRIX_COLS {
            let (nx, ny) = physical_key_norm(r, c);
            out[r][c] = match effect {
                LightingEffect::Off => [0, 0, 0],
                LightingEffect::Static => c1,
                LightingEffect::BreathingSingle => {
                    // Smooth breath with a natural brief dark pause at trough
                    let raw = (time_secs * spd * 1.45).sin() * 0.55 + 0.45;
                    let phase = raw.clamp(0.0, 1.0).powi(2);
                    lerp_rgb([0, 0, 0], c1, phase)
                }
                LightingEffect::BreathingDual => {
                    // Alternates cleanly: 0 -> c1 -> 0 -> c2 -> 0
                    let cycle = (time_secs * spd * 0.42).rem_euclid(2.0);
                    let sub = cycle.fract();
                    // Active breath over 82% of half-cycle, 18% dark pause so colors never bleed
                    let phase = if sub < 0.82 {
                        ((sub / 0.82) * std::f32::consts::PI).sin().powi(2)
                    } else {
                        0.0
                    };
                    let target = if cycle < 1.0 { c1 } else { c2 };
                    lerp_rgb([0, 0, 0], target, phase)
                }
                LightingEffect::BreathingRandom => {
                    let cycle_pos = time_secs * spd * 0.42;
                    let cycle_idx = cycle_pos.floor() as u32;
                    let sub = cycle_pos.fract();
                    let hue = ((cycle_idx.wrapping_mul(2654435761)) % 360) as f32;
                    let col = hsv_to_rgb(hue, 1.0, 1.0);
                    let phase = if sub < 0.84 {
                        ((sub / 0.84) * std::f32::consts::PI).sin().powi(2)
                    } else {
                        0.0
                    };
                    lerp_rgb([0, 0, 0], col, phase)
                }
                LightingEffect::Spectrum => {
                    let hue = (time_secs * spd * 38.0).rem_euclid(360.0);
                    hsv_to_rgb(hue, 1.0, 1.0)
                }
                LightingEffect::WaveLeft => {
                    let hue = ((nx * 360.0) + (time_secs * spd * 135.0)).rem_euclid(360.0);
                    hsv_to_rgb(hue, 1.0, 1.0)
                }
                LightingEffect::WaveRight => {
                    let hue = ((nx * 360.0) - (time_secs * spd * 135.0)).rem_euclid(360.0);
                    hsv_to_rgb(hue, 1.0, 1.0)
                }
                LightingEffect::Reactive => {
                    eval_cell_effect(LayerEffectType::AnimatedReactive, r, c, time_secs, spd, c1, c2, &ripples)
                }
                LightingEffect::Ripple => {
                    eval_cell_effect(LayerEffectType::AnimatedRipple, r, c, time_secs, spd, c1, c2, &ripples)
                }
                LightingEffect::StarlightSingle => {
                    eval_cell_effect(LayerEffectType::AnimatedStarlight, r, c, time_secs, spd, c1, c1, &ripples)
                }
                LightingEffect::StarlightDual => {
                    eval_cell_effect(LayerEffectType::AnimatedStarlight, r, c, time_secs, spd, c1, c2, &ripples)
                }
                LightingEffect::StarlightRandom => {
                    let (phase, cycle_seed) = starlight_envelope(r, c, time_secs, spd);
                    if phase <= 0.001 {
                        [0, 0, 0]
                    } else {
                        let hue = ((cycle_seed.wrapping_mul(2246822519)) % 360) as f32;
                        let col = hsv_to_rgb(hue, 1.0, 1.0);
                        lerp_rgb([0, 0, 0], col, phase)
                    }
                }
                LightingEffect::Fire => {
                    eval_cell_effect(LayerEffectType::AnimatedFire, r, c, time_secs, spd, c1, c2, &ripples)
                }
                LightingEffect::Wheel => {
                    eval_cell_effect(LayerEffectType::AnimatedWheel, r, c, time_secs, spd, c1, c2, &ripples)
                }
                LightingEffect::Tidal => {
                    eval_cell_effect(LayerEffectType::AnimatedTidal, r, c, time_secs, spd, c1, c2, &ripples)
                }
                LightingEffect::AudioMeter => {
                    let bar_col = if nx < 0.58 {
                        lerp_rgb([30, 220, 45], [180, 240, 20], nx / 0.58)
                    } else if nx < 0.82 {
                        lerp_rgb([180, 240, 20], [255, 160, 0], (nx - 0.58) / 0.24)
                    } else {
                        lerp_rgb([255, 160, 0], [255, 20, 30], (nx - 0.82) / 0.18)
                    };

                    if audio_lvl > 0.015 && nx <= audio_lvl {
                        bar_col
                    } else if audio_hold > 0.05 && (nx - audio_hold).abs() < 0.038 {
                        // Crisp peak-hold marker
                        [255, 255, 255]
                    } else {
                        let _ = ny;
                        [0, 0, 0]
                    }
                }
                LightingEffect::AmbientAwareness | LightingEffect::ChromaStudio => c1,
            };
        }
    }

    mask_unmapped_leds(&mut out);
    out
}

/// Independent pseudo-random per-key starlight twinkle envelope `(intensity_0_1, cycle_hash)`.
fn starlight_envelope(r: usize, c: usize, time_secs: f32, speed: f32) -> (f32, u32) {
    let key_seed = ((r as u32) * 1973)
        .wrapping_add((c as u32) * 9277)
        .wrapping_add(1013904223);
    let h1 = key_seed.wrapping_mul(1664525).wrapping_add(1013904223);
    // Each key gets its own unique cycle length so stars never synchronize into stripes
    let period = 1.6 + ((h1 & 0xFFFF) as f32 / 65535.0) * 2.4;
    let phase_offset = (((h1 >> 16) & 0xFFFF) as f32 / 65535.0) * period;

    let t = time_secs * speed * 1.15 + phase_offset;
    let cycle_idx = (t / period).floor() as u32;
    let sub = (t / period).fract();

    let cycle_hash = key_seed
        .wrapping_add(cycle_idx.wrapping_mul(374761393))
        .wrapping_mul(668265263);

    // Only ~38% of cycles for a given key actually light up -> natural sparse starry sky
    if (cycle_hash & 0xFF) > 98 {
        return (0.0, cycle_hash);
    }

    // Smooth fade-in and fade-out during the first 65% of the cycle
    if sub < 0.65 {
        let env = ((sub / 0.65) * std::f32::consts::PI).sin().powi(2);
        (env, cycle_hash)
    } else {
        (0.0, cycle_hash)
    }
}

/// Fast deterministic 2D value noise in `[0.0 ..= 1.0]` for organic rising Fire turbulence.
fn value_noise_2d(x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);

    let hash = |ix: i32, iy: i32| -> f32 {
        let mut n = (ix as u32)
            .wrapping_mul(374761393)
            .wrapping_add((iy as u32).wrapping_mul(668265263));
        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
        ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
    };

    let a = hash(xi, yi);
    let b = hash(xi + 1, yi);
    let c = hash(xi, yi + 1);
    let d = hash(xi + 1, yi + 1);

    let x1 = a + (b - a) * u;
    let x2 = c + (d - c) * u;
    x1 + (x2 - x1) * v
}

fn eval_cell_effect(
    effect: LayerEffectType,
    r: usize,
    c: usize,
    time_secs: f32,
    speed: f32,
    color1: [u8; 3],
    color2: [u8; 3],
    ripples: &[crate::effects_io::RippleEvent],
) -> [u8; 3] {
    let (nx, ny) = physical_key_norm(r, c);
    match effect {
        LayerEffectType::Static => color1,
        LayerEffectType::GradientHorizontal => lerp_rgb(color1, color2, nx),
        LayerEffectType::GradientVertical => lerp_rgb(color1, color2, ny),
        LayerEffectType::GradientDiagonal => {
            lerp_rgb(color1, color2, ((nx + ny) * 0.5).clamp(0.0, 1.0))
        }
        LayerEffectType::RadialGlow => {
            let dx = (nx - 0.5) * 2.1;
            let dy = (ny - 0.5) * 1.3;
            let dist = (dx * dx + dy * dy).sqrt().clamp(0.0, 1.0);
            lerp_rgb(color1, color2, dist)
        }
        LayerEffectType::SpectrumMap => hsv_to_rgb((nx * 300.0 + ny * 60.0) % 360.0, 0.95, 1.0),
        LayerEffectType::AnimatedWave => {
            let hue = ((nx * 360.0) - (time_secs * speed * 125.0)).rem_euclid(360.0);
            hsv_to_rgb(hue, 1.0, 1.0)
        }
        LayerEffectType::AnimatedBreathing => {
            let phase = ((time_secs * speed * 1.8).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            lerp_rgb(color1, color2, phase)
        }
        LayerEffectType::AnimatedWheel => {
            // Physical aspect ratio correction (15.5u wide : 6.0u tall) so the wheel is truly circular
            let dx = (nx - 0.5) * (15.5 / 6.0);
            let dy = ny - 0.5;
            let angle = dy.atan2(dx).to_degrees();
            let hue = (angle + 180.0 - time_secs * speed * 140.0).rem_euclid(360.0);
            hsv_to_rgb(hue, 1.0, 1.0)
        }
        LayerEffectType::AnimatedFire => {
            // `ny` is 0.0 at top (Esc..F12) and 1.0 at bottom (Space..Arrows).
            // Adding `time_secs` to `y` makes noise features travel toward smaller `ny` (UPWARD)!
            let t = time_secs * speed * 2.8;
            let n1 = value_noise_2d(nx * 5.5, ny * 2.8 + t);
            let n2 = value_noise_2d(nx * 11.0 + 13.7, ny * 5.2 + t * 1.65);
            let turb = n1 * 0.65 + n2 * 0.35;

            // Heat rises from hot bottom base (ny = 1.0) toward cooler flickering tips at top (ny = 0.0)
            let base_heat = 0.18 + ny * 0.68;
            let heat = (base_heat + (turb - 0.45) * 0.72).clamp(0.0, 1.0);

            if heat < 0.22 {
                lerp_rgb([0, 0, 0], [120, 8, 0], heat / 0.22)
            } else if heat < 0.52 {
                lerp_rgb([120, 8, 0], [255, 55, 0], (heat - 0.22) / 0.30)
            } else if heat < 0.80 {
                lerp_rgb([255, 55, 0], [255, 165, 10], (heat - 0.52) / 0.28)
            } else {
                lerp_rgb([255, 165, 10], [255, 245, 130], (heat - 0.80) / 0.20)
            }
        }
        LayerEffectType::AnimatedStarlight => {
            let (phase, cycle_hash) = starlight_envelope(r, c, time_secs, speed);
            if phase <= 0.001 {
                [0, 0, 0]
            } else {
                let target = if (cycle_hash & 1) == 0 {
                    color1
                } else {
                    color2
                };
                lerp_rgb([0, 0, 0], target, phase)
            }
        }
        LayerEffectType::AnimatedTidal => {
            // Smooth ocean surge from sides toward center and back with soft bright crest
            let dist_edge = (nx - 0.5).abs() * 2.0; // 1.0 at edges, 0.0 at center
            let surge = (time_secs * speed * 1.7 + ny * 0.45).sin() * 0.5 + 0.5;
            let wave_pos = (dist_edge - surge + 0.5).clamp(0.0, 1.0);
            let base = lerp_rgb(color1, color2, wave_pos);
            let foam = (1.0 - ((dist_edge - surge).abs() * 4.2)).clamp(0.0, 1.0).powi(2);
            lerp_rgb(base, [235, 250, 255], foam * 0.35)
        }
        LayerEffectType::AnimatedReactive => {
            let fade_secs = (0.95 / speed.max(0.25)).clamp(0.28, 2.0);
            let intensity = crate::effects_io::key_reactive_intensity(r, c, fade_secs);
            lerp_rgb([0, 0, 0], color1, intensity)
        }
        LayerEffectType::AnimatedRipple => {
            let now = crate::effects_io::now_secs();
            let (kx, ky) = physical_key_units(r, c);
            let wave_speed = 11.5 * speed.max(0.35); // units per second across 15.5u keyboard
            let ring_width = 1.9_f32;
            let max_radius = 18.0_f32;

            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;

            for ev in ripples {
                let age = now - ev.start_secs;
                if age < 0.0 {
                    continue;
                }
                let radius = age * wave_speed;
                if radius > max_radius {
                    continue;
                }
                let dist = (kx - ev.x_units).hypot(ky - ev.y_units);
                let delta = (dist - radius).abs();
                if delta < ring_width {
                    let ring_profile = (1.0 - delta / ring_width).powi(2);
                    let distance_fade = (1.0 - radius / max_radius).clamp(0.0, 1.0);
                    let strength = ring_profile * distance_fade;
                    let col = if color1 == [0, 0, 0] {
                        hsv_to_rgb(ev.hue_seed, 1.0, 1.0)
                    } else {
                        color1
                    };
                    acc_r += col[0] as f32 * strength;
                    acc_g += col[1] as f32 * strength;
                    acc_b += col[2] as f32 * strength;
                }
            }

            [
                acc_r.round().clamp(0.0, 255.0) as u8,
                acc_g.round().clamp(0.0, 255.0) as u8,
                acc_b.round().clamp(0.0, 255.0) as u8,
            ]
        }
    }
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    ]
}

fn draw_single_keycap(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    resp: &egui::Response,
    key: &KeyDef,
    matrix: &[[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS],
    selection: &mut [[bool; MATRIX_COLS]; MATRIX_ROWS],
    profile: &mut ChromaProfile,
    tool: StudioTool,
    brush_color: &mut [u8; 3],
    font_size: f32,
) -> bool {
    let mut modified = false;
    let [r, g, b] = matrix[key.dev_row][key.dev_col];
    let is_sel = selection[key.dev_row][key.dev_col];
    let has_override = profile.custom_keys[key.dev_row][key.dev_col].is_some();

    if resp.clicked() || (resp.dragged() && ui.input(|i| i.pointer.primary_down())) {
        match tool {
            StudioTool::Select => {
                if resp.clicked() {
                    selection[key.dev_row][key.dev_col] = !is_sel;
                } else {
                    selection[key.dev_row][key.dev_col] = true;
                }
            }
            StudioTool::Brush => {
                if profile.custom_keys[key.dev_row][key.dev_col] != Some(*brush_color) {
                    profile.custom_keys[key.dev_row][key.dev_col] = Some(*brush_color);
                    modified = true;
                }
            }
            StudioTool::Eyedropper => {
                *brush_color = [r, g, b];
            }
            StudioTool::Eraser => {
                if profile.custom_keys[key.dev_row][key.dev_col] != Some([0, 0, 0]) {
                    profile.custom_keys[key.dev_row][key.dev_col] = Some([0, 0, 0]);
                    modified = true;
                }
            }
        }
    }

    if resp.secondary_clicked() {
        if profile.custom_keys[key.dev_row][key.dev_col].is_some() {
            profile.custom_keys[key.dev_row][key.dev_col] = None;
            modified = true;
        } else {
            selection[key.dev_row][key.dev_col] = !is_sel;
        }
    }

    let painter = ui.painter();
    let fill_color = egui::Color32::from_rgb(r.max(18), g.max(20), b.max(24));
    painter.rect_filled(rect, 3.5, egui::Color32::from_rgb(20, 22, 26));
    let inner = rect.shrink(1.2);
    painter.rect_filled(inner, 3.0, fill_color);

    let border_stroke = if is_sel {
        egui::Stroke::new(1.8_f32, egui::Color32::from_rgb(255, 255, 255))
    } else if resp.hovered() {
        egui::Stroke::new(1.4_f32, egui::Color32::from_rgb(68, 214, 44))
    } else if has_override {
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(180, 190, 200))
    } else {
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(45, 50, 58))
    };
    painter.rect_stroke(rect, 3.5, border_stroke);

    let luma = 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32);
    let text_color = if luma > 150.0 {
        egui::Color32::from_rgb(12, 14, 16)
    } else {
        egui::Color32::from_rgb(235, 240, 245)
    };

    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        key.label,
        egui::FontId::proportional(font_size),
        text_color,
    );

    modified
}

/// Interactive visual Razer Blade 15 keyboard canvas for Chroma Studio.
/// Returns `true` if any key color was modified directly by Brush/Eraser.
pub fn draw_keyboard_canvas(
    ui: &mut egui::Ui,
    matrix: &[[[u8; 3]; MATRIX_COLS]; MATRIX_ROWS],
    selection: &mut [[bool; MATRIX_COLS]; MATRIX_ROWS],
    profile: &mut ChromaProfile,
    tool: StudioTool,
    brush_color: &mut [u8; 3],
) -> bool {
    let mut modified = false;
    let gap = 3.0_f32;

    egui::Frame::none()
        .fill(egui::Color32::from_rgb(13, 15, 18))
        .stroke(egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgb(38, 44, 52),
        ))
        .rounding(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            let inner_w = ui.available_width().max(320.0);
            let unit_w = (inner_w + gap) / 15.5;
            let row_h = (unit_w * 0.85).clamp(26.0, 42.0);
            let font_sz = (unit_w * 0.23).clamp(9.0, 11.5);

            for vrow in 0..6 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let row_keys: Vec<&KeyDef> =
                        BLADE_15_KEYS.iter().filter(|k| k.visual_row == vrow).collect();

                    let mut idx = 0;
                    while idx < row_keys.len() {
                        let key = row_keys[idx];
                        // In row 5, stack Up (↑) and Down (↓) vertically in a single 1.0u slot
                        if vrow == 5
                            && key.label == "↑"
                            && idx + 1 < row_keys.len()
                            && row_keys[idx + 1].label == "↓"
                        {
                            let key_up = key;
                            let key_down = row_keys[idx + 1];
                            let kw = (key_up.width_units * unit_w - gap).max(12.0);
                            let half_h = (row_h - 2.0) * 0.5;
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let (r_up, resp_up) = ui.allocate_exact_size(
                                    egui::vec2(kw, half_h),
                                    egui::Sense::click_and_drag(),
                                );
                                if draw_single_keycap(
                                    ui,
                                    r_up,
                                    &resp_up,
                                    key_up,
                                    matrix,
                                    selection,
                                    profile,
                                    tool,
                                    brush_color,
                                    font_sz * 0.88,
                                ) {
                                    modified = true;
                                }
                                let (r_dn, resp_dn) = ui.allocate_exact_size(
                                    egui::vec2(kw, half_h),
                                    egui::Sense::click_and_drag(),
                                );
                                if draw_single_keycap(
                                    ui,
                                    r_dn,
                                    &resp_dn,
                                    key_down,
                                    matrix,
                                    selection,
                                    profile,
                                    tool,
                                    brush_color,
                                    font_sz * 0.88,
                                ) {
                                    modified = true;
                                }
                            });
                            idx += 2;
                            continue;
                        }

                        let kw = (key.width_units * unit_w - gap).max(12.0);
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(kw, row_h),
                            egui::Sense::click_and_drag(),
                        );
                        if draw_single_keycap(
                            ui,
                            rect,
                            &resp,
                            key,
                            matrix,
                            selection,
                            profile,
                            tool,
                            brush_color,
                            font_sz,
                        ) {
                            modified = true;
                        }
                        idx += 1;
                    }
                });
                if vrow < 5 {
                    ui.add_space(gap);
                }
            }
        });

    modified
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blade_15_layout_has_80_unique_valid_keys() {
        assert_eq!(BLADE_15_KEYS.len(), 80);
        let mut seen = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for k in BLADE_15_KEYS {
            assert!(k.dev_row < MATRIX_ROWS, "row out of bounds for {}", k.label);
            assert!(k.dev_col < MATRIX_COLS, "col out of bounds for {}", k.label);
            assert!(
                !seen[k.dev_row][k.dev_col],
                "duplicate matrix cell ({}, {}) on {}",
                k.dev_row,
                k.dev_col,
                k.label
            );
            seen[k.dev_row][k.dev_col] = true;
        }
    }

    #[test]
    fn unmapped_matrix_cells_stay_zeroed() {
        let mut mapped = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for k in BLADE_15_KEYS {
            mapped[k.dev_row][k.dev_col] = true;
        }

        let quick = render_quick_effect_matrix(
            LightingEffect::Static,
            1.0,
            2,
            [255, 128, 64],
            [0, 255, 128],
        );
        let studio = ChromaProfile::preset_razer_gamer().render_matrix(1.0);

        for r in 0..MATRIX_ROWS {
            for c in 0..MATRIX_COLS {
                if !mapped[r][c] {
                    assert_eq!(quick[r][c], [0, 0, 0], "unmapped quick cell ({r}, {c}) non-zero");
                    assert_eq!(studio[r][c], [0, 0, 0], "unmapped studio cell ({r}, {c}) non-zero");
                } else {
                    assert_eq!(quick[r][c], [255, 128, 64]);
                }
            }
        }
    }
}
