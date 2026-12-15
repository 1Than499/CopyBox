/// Single Source of Truth theme palette & alpha math (1:1 port of v3.9.0 ThemePalette.cs)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn with_alpha(self, a: u8) -> Rgba {
        Rgba {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_f32_tuple(self) -> (f32, f32, f32, f32) {
        (
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PaletteSpec {
    pub is_light: bool,
    pub canvas: Rgb,
    pub header: Rgb,
    pub surface: Rgb,
    pub surface_hover: Rgb,
    pub border: Rgb,
    pub text_primary: Rgb,
    pub text_secondary: Rgb,
    pub accent: Rgb,
    pub code_bg: Rgb,
    pub code_text: Rgb,
    pub input_bg: Rgb,
    pub code_key: Rgb,
    pub code_str: Rgb,
    pub code_brace: Rgb,
    pub code_num: Rgb,
}

pub const DARK_SPEC: PaletteSpec = PaletteSpec {
    is_light: false,
    canvas: Rgb::new(0x11, 0x11, 0x14),
    header: Rgb::new(0x14, 0x14, 0x18),
    surface: Rgb::new(0x18, 0x18, 0x1C),
    surface_hover: Rgb::new(0x23, 0x23, 0x29),
    border: Rgb::new(0x27, 0x27, 0x2E),
    text_primary: Rgb::new(0xF4, 0xF4, 0xF5),
    text_secondary: Rgb::new(0x8E, 0x8E, 0x96),
    accent: Rgb::new(0x3B, 0x82, 0xF6),
    code_bg: Rgb::new(0x12, 0x12, 0x16),
    code_text: Rgb::new(0xA1, 0xE3, 0xCB),
    input_bg: Rgb::new(0x15, 0x15, 0x19),
    code_key: Rgb::new(0x7D, 0xD3, 0xFC),
    code_str: Rgb::new(0xFB, 0xBF, 0x24),
    code_brace: Rgb::new(0x94, 0xA3, 0xB8),
    code_num: Rgb::new(0xC0, 0x84, 0xFC),
};

pub const LIGHT_SPEC: PaletteSpec = PaletteSpec {
    is_light: true,
    canvas: Rgb::new(0xF5, 0xF5, 0xF7),
    header: Rgb::new(0xFA, 0xFA, 0xFC),
    surface: Rgb::new(0xFF, 0xFF, 0xFF),
    surface_hover: Rgb::new(0xEE, 0xEE, 0xF1),
    border: Rgb::new(0xE2, 0xE2, 0xE7),
    text_primary: Rgb::new(0x1D, 0x1D, 0x1F),
    text_secondary: Rgb::new(0x6E, 0x6E, 0x73),
    accent: Rgb::new(0x00, 0x7A, 0xFF),
    code_bg: Rgb::new(0xF0, 0xF0, 0xF4),
    code_text: Rgb::new(0x0F, 0x76, 0x6E),
    input_bg: Rgb::new(0xEC, 0xEC, 0xF0),
    code_key: Rgb::new(0x03, 0x69, 0xA1),
    code_str: Rgb::new(0xB4, 0x53, 0x09),
    code_brace: Rgb::new(0x47, 0x55, 0x69),
    code_num: Rgb::new(0x7E, 0x22, 0xCE),
};

pub const AURORA_SPEC: PaletteSpec = PaletteSpec {
    is_light: false,
    canvas: Rgb::new(0x10, 0x16, 0x15),
    header: Rgb::new(0x12, 0x1A, 0x19),
    surface: Rgb::new(0x16, 0x1F, 0x1D),
    surface_hover: Rgb::new(0x1F, 0x2C, 0x29),
    border: Rgb::new(0x25, 0x35, 0x32),
    text_primary: Rgb::new(0xEE, 0xF7, 0xF4),
    text_secondary: Rgb::new(0x88, 0xA8, 0x9E),
    accent: Rgb::new(0x10, 0xB9, 0x81),
    code_bg: Rgb::new(0x0E, 0x14, 0x13),
    code_text: Rgb::new(0x6E, 0xE7, 0xB7),
    input_bg: Rgb::new(0x12, 0x1A, 0x19),
    code_key: Rgb::new(0x7D, 0xD3, 0xFC),
    code_str: Rgb::new(0xFB, 0xBF, 0x24),
    code_brace: Rgb::new(0x94, 0xA3, 0xB8),
    code_num: Rgb::new(0xC0, 0x84, 0xFC),
};

pub const SUNSET_SPEC: PaletteSpec = PaletteSpec {
    is_light: false,
    canvas: Rgb::new(0x17, 0x12, 0x16),
    header: Rgb::new(0x1B, 0x15, 0x1A),
    surface: Rgb::new(0x20, 0x18, 0x1F),
    surface_hover: Rgb::new(0x2B, 0x20, 0x2A),
    border: Rgb::new(0x36, 0x28, 0x34),
    text_primary: Rgb::new(0xFA, 0xF2, 0xF4),
    text_secondary: Rgb::new(0xAD, 0x92, 0x9E),
    accent: Rgb::new(0xF9, 0x73, 0x16),
    code_bg: Rgb::new(0x14, 0x10, 0x14),
    code_text: Rgb::new(0xFD, 0xBA, 0x74),
    input_bg: Rgb::new(0x1B, 0x15, 0x1A),
    code_key: Rgb::new(0x7D, 0xD3, 0xFC),
    code_str: Rgb::new(0xFB, 0xBF, 0x24),
    code_brace: Rgb::new(0x94, 0xA3, 0xB8),
    code_num: Rgb::new(0xC0, 0x84, 0xFC),
};

pub const OCEAN_SPEC: PaletteSpec = PaletteSpec {
    is_light: false,
    canvas: Rgb::new(0x0F, 0x14, 0x1B),
    header: Rgb::new(0x12, 0x18, 0x21),
    surface: Rgb::new(0x16, 0x1E, 0x29),
    surface_hover: Rgb::new(0x1E, 0x29, 0x38),
    border: Rgb::new(0x26, 0x33, 0x45),
    text_primary: Rgb::new(0xF0, 0xF6, 0xFC),
    text_secondary: Rgb::new(0x8B, 0x9E, 0xB4),
    accent: Rgb::new(0x0E, 0xA5, 0xE9),
    code_bg: Rgb::new(0x0C, 0x11, 0x17),
    code_text: Rgb::new(0x7D, 0xD3, 0xFC),
    input_bg: Rgb::new(0x12, 0x18, 0x21),
    code_key: Rgb::new(0x7D, 0xD3, 0xFC),
    code_str: Rgb::new(0xFB, 0xBF, 0x24),
    code_brace: Rgb::new(0x94, 0xA3, 0xB8),
    code_num: Rgb::new(0xC0, 0x84, 0xFC),
};

/// Resolves `"System"` dynamically against Windows' `AppsUseLightTheme` flag.
pub fn resolve_theme_mode(theme_mode: &str, system_is_light: bool) -> &str {
    if theme_mode.eq_ignore_ascii_case("System") {
        if system_is_light {
            "Light"
        } else {
            "Dark"
        }
    } else {
        theme_mode
    }
}

pub fn get_spec(theme_mode: &str) -> PaletteSpec {
    get_spec_with_system(theme_mode, false)
}

pub fn get_spec_with_system(theme_mode: &str, system_is_light: bool) -> PaletteSpec {
    let eff = resolve_theme_mode(theme_mode, system_is_light);
    if eff.eq_ignore_ascii_case("Light") {
        LIGHT_SPEC
    } else if eff.eq_ignore_ascii_case("Aurora") {
        AURORA_SPEC
    } else if eff.eq_ignore_ascii_case("Sunset") {
        SUNSET_SPEC
    } else if eff.eq_ignore_ascii_case("Ocean") {
        OCEAN_SPEC
    } else {
        DARK_SPEC
    }
}

pub fn is_light_theme(theme_mode: &str) -> bool {
    is_light_theme_with_system(theme_mode, false)
}

pub fn is_light_theme_with_system(theme_mode: &str, system_is_light: bool) -> bool {
    resolve_theme_mode(theme_mode, system_is_light).eq_ignore_ascii_case("Light")
}

/// 0% transparency = 1.0 fully opaque; prevent bogus <= 0.001 values from clamping to 0.15 (85% transparency)
pub fn normalize_window_opacity(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.001 {
        1.0
    } else {
        raw.clamp(0.15, 1.0)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ComputedAlphas {
    pub canvas_alpha: u8,
    pub header_alpha: u8,
    pub card_alpha: u8,
}

pub fn compute_alphas(backdrop_material: &str, raw_opacity: f64) -> ComputedAlphas {
    let op = normalize_window_opacity(raw_opacity);
    let is_mica = backdrop_material.eq_ignore_ascii_case("Mica");
    let is_acrylic = backdrop_material.eq_ignore_ascii_case("Acrylic");

    if (is_mica || is_acrylic) && op >= 0.99 {
        let base_alpha = (op * 255.0).round() as i32;
        let canvas_a = if is_acrylic {
            (base_alpha - 60).clamp(38, 255) as u8
        } else {
            (base_alpha - 25).clamp(72, 255) as u8
        };
        let header_a = (canvas_a as i32 + 24).clamp(64, 255) as u8;
        let card_a = (canvas_a as i32 + 42).clamp(118, 255) as u8;
        ComputedAlphas {
            canvas_alpha: canvas_a,
            header_alpha: header_a,
            card_alpha: card_a,
        }
    } else if op >= 0.995 {
        ComputedAlphas {
            canvas_alpha: 255,
            header_alpha: 255,
            card_alpha: 255,
        }
    } else {
        // Per-pixel background-only translucency with Porter-Duff SRC_OVER compensation:
        // Header and cards composite on top of canvas_bg, so solving each layer's alpha
        // against a linear target composite opacity prevents heavy double-alpha stacking
        // while keeping clean glass backing behind 100% opaque (alpha=255) text & icons.
        let a_canvas = (0.08 + 0.92 * op.powf(1.6)).clamp(0.12, 0.98);
        let eff_header = (0.22 + 0.78 * op).clamp(0.28, 0.99);
        let eff_card = (0.24 + 0.76 * op).clamp(0.30, 0.99);
        let inv = (1.0 - a_canvas).max(0.01);
        let a_header = ((eff_header - a_canvas) / inv).clamp(0.20, 0.95);
        let a_card = ((eff_card - a_canvas) / inv).clamp(0.24, 0.96);
        ComputedAlphas {
            canvas_alpha: (a_canvas * 255.0).round().clamp(30.0, 255.0) as u8,
            header_alpha: (a_header * 255.0).round().clamp(48.0, 255.0) as u8,
            card_alpha: (a_card * 255.0).round().clamp(60.0, 255.0) as u8,
        }
    }
}
