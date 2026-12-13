//! Design tokens: the Windows 11 / Fluent look, expressed as plain numbers so
//! the drawing code never hardcodes a colour.

use crate::config::{Config, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const TRANSPARENT: Rgba = Rgba::rgba(0, 0, 0, 0);
    pub const WHITE: Rgba = Rgba::rgb(255, 255, 255);
    pub const BLACK: Rgba = Rgba::rgb(0, 0, 0);

    /// Scale the alpha channel, keeping the colour.
    pub fn with_alpha(self, alpha: u8) -> Self {
        Self { a: alpha, ..self }
    }

    /// Same colour, alpha given in 0..=1.
    pub fn fade(self, alpha: f32) -> Self {
        self.with_alpha((alpha.clamp(0.0, 1.0) * self.a as f32).round() as u8)
    }

    pub fn mix(self, other: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgba {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    /// `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn from_hex(text: &str) -> Option<Rgba> {
        let hex = text.trim().trim_start_matches('#');
        let digit = |c: u8| -> Option<u8> {
            match c {
                b'0'..=b'9' => Some(c - b'0'),
                b'a'..=b'f' => Some(c - b'a' + 10),
                b'A'..=b'F' => Some(c - b'A' + 10),
                _ => None,
            }
        };
        let bytes = hex.as_bytes();
        match bytes.len() {
            3 => {
                let mut out = [0u8; 3];
                for (i, c) in bytes.iter().enumerate() {
                    let v = digit(*c)?;
                    out[i] = v * 17;
                }
                Some(Rgba::rgb(out[0], out[1], out[2]))
            }
            6 | 8 => {
                let mut out = [255u8; 4];
                for i in 0..bytes.len() / 2 {
                    out[i] = digit(bytes[i * 2])? * 16 + digit(bytes[i * 2 + 1])?;
                }
                Some(Rgba::rgba(out[0], out[1], out[2], out[3]))
            }
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Relative luminance, used to pick readable text on top of the accent.
    pub fn luminance(self) -> f32 {
        (0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32) / 255.0
    }
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub dark: bool,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub on_accent: Rgba,
    /// Panel background.
    pub surface: Rgba,
    /// Slightly raised areas: search box, list rows.
    pub surface_alt: Rgba,
    pub surface_hover: Rgba,
    pub surface_pressed: Rgba,
    /// Flyouts (start menu, calendar) — the "mica" layer.
    pub flyout: Rgba,
    pub stroke: Rgba,
    pub stroke_strong: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_disabled: Rgba,
    pub danger: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub shadow: Rgba,
    pub radius: f32,
    pub radius_lg: f32,
    pub animations: bool,
    pub speed: f32,
    pub transparency: f32,
    /// Glyph weight the shell draws with.
    pub icons: crate::config::IconStyle,
}

impl Theme {
    pub fn windows11(dark: bool) -> Theme {
        if dark {
            Theme {
                dark: true,
                accent: Rgba::rgb(0x4c, 0xc2, 0xff),
                accent_hover: Rgba::rgb(0x6c, 0xcf, 0xff),
                accent_pressed: Rgba::rgb(0x3a, 0xa9, 0xe0),
                on_accent: Rgba::rgb(0x00, 0x1e, 0x2b),
                surface: Rgba::rgba(0x20, 0x20, 0x20, 0xee),
                surface_alt: Rgba::rgba(0x2c, 0x2c, 0x2c, 0xff),
                surface_hover: Rgba::rgba(0x3a, 0x3a, 0x3a, 0xff),
                surface_pressed: Rgba::rgba(0x2a, 0x2a, 0x2a, 0xff),
                flyout: Rgba::rgba(0x2b, 0x2b, 0x2b, 0xf2),
                stroke: Rgba::rgba(0xff, 0xff, 0xff, 0x14),
                stroke_strong: Rgba::rgba(0xff, 0xff, 0xff, 0x26),
                text: Rgba::rgb(0xff, 0xff, 0xff),
                text_secondary: Rgba::rgba(0xff, 0xff, 0xff, 0xb0),
                text_disabled: Rgba::rgba(0xff, 0xff, 0xff, 0x5c),
                danger: Rgba::rgb(0xff, 0x99, 0xa4),
                success: Rgba::rgb(0x6c, 0xcb, 0x5f),
                warning: Rgba::rgb(0xfc, 0xe1, 0x00),
                shadow: Rgba::rgba(0, 0, 0, 0x66),
                radius: 8.0,
                radius_lg: 12.0,
                animations: true,
                speed: 1.0,
                transparency: 0.18,
                icons: crate::config::IconStyle::Fluent,
            }
        } else {
            Theme {
                dark: false,
                accent: Rgba::rgb(0x00, 0x5f, 0xb8),
                accent_hover: Rgba::rgb(0x00, 0x78, 0xd4),
                accent_pressed: Rgba::rgb(0x00, 0x4c, 0x93),
                on_accent: Rgba::rgb(0xff, 0xff, 0xff),
                surface: Rgba::rgba(0xf3, 0xf3, 0xf3, 0xf0),
                surface_alt: Rgba::rgba(0xfa, 0xfa, 0xfa, 0xff),
                surface_hover: Rgba::rgba(0xe9, 0xe9, 0xe9, 0xff),
                surface_pressed: Rgba::rgba(0xdd, 0xdd, 0xdd, 0xff),
                flyout: Rgba::rgba(0xf9, 0xf9, 0xf9, 0xf5),
                stroke: Rgba::rgba(0, 0, 0, 0x1a),
                stroke_strong: Rgba::rgba(0, 0, 0, 0x33),
                text: Rgba::rgb(0x1b, 0x1b, 0x1b),
                text_secondary: Rgba::rgba(0x1b, 0x1b, 0x1b, 0x99),
                text_disabled: Rgba::rgba(0x1b, 0x1b, 0x1b, 0x4d),
                danger: Rgba::rgb(0xc4, 0x2b, 0x1c),
                success: Rgba::rgb(0x0f, 0x7b, 0x0f),
                warning: Rgba::rgb(0x9d, 0x5d, 0x00),
                shadow: Rgba::rgba(0, 0, 0, 0x3d),
                radius: 8.0,
                radius_lg: 12.0,
                animations: true,
                speed: 1.0,
                transparency: 0.18,
                icons: crate::config::IconStyle::Fluent,
            }
        }
    }

    /// The macOS look: translucent vibrancy greys, calm blue accent, 10 px
    /// rounded controls and slightly larger type. Same renderer, different
    /// tokens — menus, panel and settings all follow.
    pub fn macos(dark: bool) -> Theme {
        if dark {
            Theme {
                dark: true,
                accent: Rgba::rgb(0x0a, 0x84, 0xff),
                accent_hover: Rgba::rgb(0x40, 0x9d, 0xff),
                accent_pressed: Rgba::rgb(0x00, 0x6f, 0xdb),
                on_accent: Rgba::WHITE,
                // Window vibrancy: a light translucent grey over a dim
                // desktop, not the flat Windows 11 charcoal.
                surface: Rgba::rgba(0x1e, 0x1e, 0x20, 0xe6),
                surface_alt: Rgba::rgba(0x2c, 0x2c, 0x2e, 0xff),
                surface_hover: Rgba::rgba(0x3a, 0x3a, 0x3c, 0xff),
                surface_pressed: Rgba::rgba(0x48, 0x48, 0x4a, 0xff),
                flyout: Rgba::rgba(0x24, 0x24, 0x26, 0xf0),
                stroke: Rgba::rgba(0xff, 0xff, 0xff, 0x1a),
                stroke_strong: Rgba::rgba(0xff, 0xff, 0xff, 0x2e),
                text: Rgba::rgb(0xf5, 0xf5, 0xf7),
                text_secondary: Rgba::rgba(0xf5, 0xf5, 0xf7, 0xb3),
                text_disabled: Rgba::rgba(0xf5, 0xf5, 0xf7, 0x66),
                danger: Rgba::rgb(0xff, 0x45, 0x3a),
                success: Rgba::rgb(0x30, 0xd1, 0x58),
                warning: Rgba::rgb(0xff, 0x9f, 0x0a),
                shadow: Rgba::rgba(0, 0, 0, 0x73),
                radius: 10.0,
                radius_lg: 14.0,
                animations: true,
                speed: 1.0,
                transparency: 0.22,
                icons: crate::config::IconStyle::Fluent,
            }
        } else {
            Theme {
                dark: false,
                accent: Rgba::rgb(0x00, 0x7a, 0xff),
                accent_hover: Rgba::rgb(0x33, 0x94, 0xff),
                accent_pressed: Rgba::rgb(0x00, 0x62, 0xcc),
                on_accent: Rgba::WHITE,
                surface: Rgba::rgba(0xf2, 0xf2, 0xf5, 0xf0),
                surface_alt: Rgba::rgba(0xff, 0xff, 0xff, 0xff),
                surface_hover: Rgba::rgba(0xe8, 0xe8, 0xec, 0xff),
                surface_pressed: Rgba::rgba(0xd8, 0xd8, 0xdd, 0xff),
                flyout: Rgba::rgba(0xf7, 0xf7, 0xfa, 0xf5),
                stroke: Rgba::rgba(0, 0, 0, 0x18),
                stroke_strong: Rgba::rgba(0, 0, 0, 0x30),
                text: Rgba::rgb(0x1d, 0x1d, 0x1f),
                text_secondary: Rgba::rgba(0x1d, 0x1d, 0x1f, 0x99),
                text_disabled: Rgba::rgba(0x1d, 0x1d, 0x1f, 0x4d),
                danger: Rgba::rgb(0xd7, 0x00, 0x15),
                success: Rgba::rgb(0x1a, 0x8f, 0x2e),
                warning: Rgba::rgb(0xb2, 0x5c, 0x00),
                shadow: Rgba::rgba(0, 0, 0, 0x40),
                radius: 10.0,
                radius_lg: 14.0,
                animations: true,
                speed: 1.0,
                transparency: 0.22,
                icons: crate::config::IconStyle::Fluent,
            }
        }
    }

    pub fn from_config(cfg: &Config) -> Theme {
        let dark = match cfg.theme.mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::Auto => detect_dark(),
        };
        let mut theme = match cfg.theme.style {
            crate::config::ThemeStyle::Windows11 => Theme::windows11(dark),
            crate::config::ThemeStyle::MacOs => Theme::macos(dark),
        };
        if let Some(accent) = Rgba::from_hex(&cfg.theme.accent) {
            theme.accent = accent;
            theme.accent_hover = accent.mix(Rgba::WHITE, 0.18);
            theme.accent_pressed = accent.mix(Rgba::BLACK, 0.18);
            theme.on_accent = if accent.luminance() > 0.55 {
                Rgba::rgb(0x10, 0x10, 0x10)
            } else {
                Rgba::WHITE
            };
        }
        theme.animations = cfg.theme.animations;
        theme.icons = cfg.theme.icons;
        theme.speed = cfg.theme.animation_speed.max(0.1);
        theme.transparency = cfg.theme.transparency.clamp(0.0, 0.9);
        theme.radius = cfg.theme.corner_radius.clamp(0.0, 24.0);
        theme.radius_lg = (theme.radius * 1.5).min(28.0);
        theme
    }

    /// Duration of a standard Windows 11 transition (roughly 200 ms).
    pub fn ms(&self, base_ms: f32) -> f32 {
        if self.animations {
            base_ms / self.speed
        } else {
            0.0
        }
    }

    /// Panel and flyout backgrounds get more opaque as transparency goes down.
    pub fn panel_bg(&self) -> Rgba {
        let alpha = (255.0 * (1.0 - self.transparency)).clamp(120.0, 255.0) as u8;
        self.surface.with_alpha(alpha)
    }

    pub fn flyout_bg(&self) -> Rgba {
        let alpha = (255.0 * (1.0 - self.transparency * 0.85)).clamp(140.0, 255.0) as u8;
        self.flyout.with_alpha(alpha)
    }

    /// Subtle two-stop gradient standing in for mica/acrylic.
    pub fn mica_gradient(&self) -> [Rgba; 2] {
        let top = self.flyout_bg();
        let bottom = top.mix(if self.dark { Rgba::BLACK } else { Rgba::WHITE }, 0.06);
        [top, bottom]
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme::windows11(true)
    }
}

/// Best-effort detection of the desktop's light/dark preference.
fn detect_dark() -> bool {
    if let Ok(theme) = std::env::var("VETRO_THEME") {
        let t = theme.to_lowercase();
        if t.contains("light") {
            return false;
        }
        if t.contains("dark") {
            return true;
        }
    }
    if let Ok(gtk) = std::env::var("GTK_THEME") {
        if gtk.to_lowercase().contains("dark") {
            return true;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let c = Rgba::from_hex("#0078D4").unwrap();
        assert_eq!((c.r, c.g, c.b, c.a), (0x00, 0x78, 0xd4, 0xff));
        assert_eq!(c.to_hex(), "#0078d4");
        assert_eq!(Rgba::from_hex("#abc").unwrap(), Rgba::rgb(0xaa, 0xbb, 0xcc));
        assert!(Rgba::from_hex("nope").is_none());
    }

    #[test]
    fn mix_is_linear() {
        let a = Rgba::rgb(0, 0, 0);
        let b = Rgba::rgb(255, 255, 255);
        assert_eq!(a.mix(b, 0.5).r, 128);
    }

    #[test]
    fn accent_picks_readable_text() {
        let mut cfg = Config::default();
        cfg.theme.accent = "#ffffff".into();
        let theme = Theme::from_config(&cfg);
        assert!(theme.on_accent.luminance() < 0.5);
    }
}
