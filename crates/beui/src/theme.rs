//! beUI design tokens layered on Rune's built-in theme.
//!
//! Rune already ships light/dark themes (`tok::theme`) with platform-aware
//! neutrals, and most of beUI's look comes from its accent palette and pill
//! radii — so this layer adds those on top of the base theme instead of
//! replacing it.

use rune::{Color, hex, tok};

/// beUI accent (indigo). Initial value; to be matched pixel-exact with the beUI.dev palette.
pub const ACCENT: &str = "#6366f1";
/// Hover step of the accent ramp.
pub const ACCENT_HOVER: &str = "#818cf8";
/// Press step of the accent ramp.
pub const ACCENT_PRESS: &str = "#4f46e5";
/// Text placed on accent fills.
pub const ON_ACCENT: &str = "#ffffff";
/// Destructive action red.
pub const DANGER: &str = "#ef4444";
/// Hover step of the danger ramp.
pub const DANGER_HOVER: &str = "#f87171";
/// Press step of the danger ramp.
pub const DANGER_PRESS: &str = "#dc2626";
/// Success green (Tailwind emerald-500).
pub const SUCCESS: &str = "#10b981";
/// Success text on tinted surfaces — emerald-700 in light.
pub const SUCCESS_TEXT: &str = "#047857";
/// Success text in dark — emerald-400.
pub const SUCCESS_TEXT_DARK: &str = "#34d399";
/// Warning amber (Tailwind amber-500).
pub const WARNING: &str = "#f59e0b";
/// Warning text on tinted surfaces — amber-800 in light.
pub const WARNING_TEXT: &str = "#92400e";
/// Warning text in dark — amber-300.
pub const WARNING_TEXT_DARK: &str = "#fcd34d";

fn c(s: &str) -> Color {
    hex(s).unwrap_or_else(|| panic!("invalid color constant: {s}"))
}

/// beUI view of Rune's theme: the platform base plus beUI's accent ramp.
#[derive(Clone, Copy, Debug)]
pub struct BeuiTheme {
    pub dark: bool,
    // Base theme, re-exposed so components never need the raw `tok` import.
    pub bg: Color,
    pub card: Color,
    pub card_border: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub separator: Color,
    pub control_track: Color,
    pub control_off: Color,
    pub knob: Color,
    pub hover: Color,
    pub press: Color,
    // beUI accent ramp.
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_press: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub danger_press: Color,
    // beUI status ramp (success / warning tints and their text tones).
    pub success: Color,
    pub success_text: Color,
    pub warning: Color,
    pub warning_text: Color,
}

/// Builds the beUI theme for the requested color scheme.
pub fn theme(dark: bool) -> BeuiTheme {
    let t = tok::theme(dark);
    BeuiTheme {
        dark,
        bg: t.bg,
        card: t.card,
        card_border: t.card_border,
        text: t.text,
        text_secondary: t.text_secondary,
        separator: t.separator,
        control_track: t.control_track,
        control_off: t.control_off,
        knob: t.knob,
        hover: t.hover,
        press: t.press,
        accent: c(ACCENT),
        accent_hover: c(ACCENT_HOVER),
        accent_press: c(ACCENT_PRESS),
        on_accent: c(ON_ACCENT),
        danger: c(DANGER),
        danger_hover: c(DANGER_HOVER),
        danger_press: c(DANGER_PRESS),
        success: c(SUCCESS),
        success_text: c(if dark {
            SUCCESS_TEXT_DARK
        } else {
            SUCCESS_TEXT
        }),
        warning: c(WARNING),
        warning_text: c(if dark {
            WARNING_TEXT_DARK
        } else {
            WARNING_TEXT
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_resolves_both_schemes() {
        for dark in [false, true] {
            let t = theme(dark);
            assert_eq!(t.dark, dark);
            assert_ne!(c(ACCENT), c(DANGER));
            assert_ne!(t.accent, t.bg);
            assert_ne!(t.success, t.warning);
            // The text tone flips with the scheme.
            let t_other = theme(!dark);
            assert_ne!(t.success_text, t_other.success_text);
            assert_ne!(t.warning_text, t_other.warning_text);
        }
    }
}
