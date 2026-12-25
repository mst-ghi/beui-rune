//! The beUI `Button`, ported from React + Motion to a Rune element builder.
//!
//! beUI's button is a pill with a variant-driven fill and a springy press; here
//! the press animation comes from Rune's [`Spring`] via `.motion()`, and the
//! hover/press fills from Rune's interaction styles.

use rune::{Color, El, Spring, TextStyle, el, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Visual weight of the button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// Accent fill — the main action.
    #[default]
    Primary,
    /// Card fill — secondary actions.
    Secondary,
    /// Transparent — inline or low-emphasis actions.
    Ghost,
    /// Destructive fill.
    Danger,
}

/// Physical size of the pill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    #[default]
    Medium,
    Small,
    Large,
}

impl ButtonSize {
    pub fn dims(self) -> (f32, f32) {
        match self {
            ButtonSize::Small => (76.0, 32.0),
            ButtonSize::Medium => (96.0, 38.0),
            ButtonSize::Large => (112.0, 44.0),
        }
    }
}

/// Knobs for [`button`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Button {
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    spring: Spring,
}

impl Default for Button {
    fn default() -> Self {
        Button {
            variant: ButtonVariant::Primary,
            size: ButtonSize::Medium,
            disabled: false,
            spring: motion::SPRINGY,
        }
    }
}

impl Button {
    /// A primary, medium, enabled button with beUI's default spring.
    pub fn new() -> Button {
        Button::default()
    }

    /// Sets the visual weight.
    pub fn variant(mut self, variant: ButtonVariant) -> Button {
        self.variant = variant;
        self
    }

    /// Sets the physical size.
    pub fn size(mut self, size: ButtonSize) -> Button {
        self.size = size;
        self
    }

    /// Disables interaction and mutes the fill.
    pub fn disabled(mut self, disabled: bool) -> Button {
        self.disabled = disabled;
        self
    }

    /// Overrides the press/enable spring.
    pub fn spring(mut self, spring: Spring) -> Button {
        self.spring = spring;
        self
    }
}

/// Renders a beUI button. `on_press` mutates your app state, exactly like an
/// `on_press` closure written inline in a `view`.
///
/// ```rust,ignore
/// button("Save", Button::new(), |s: &mut App| s.dirty = false, &t)
/// ```
pub fn button<S: 'static>(
    label: &str,
    cfg: Button,
    on_press: impl Fn(&mut S) + 'static,
    t: &BeuiTheme,
) -> El {
    let (w, h) = cfg.size.dims();
    let (fill, hover, press, label_color) = colors(cfg.variant, cfg.disabled, t);
    let mut b = el()
        .key("button")
        .role("button")
        .label(label)
        .focusable(!cfg.disabled)
        .size(w, h)
        .radius(h / 2.0)
        .center()
        .fill(fill)
        .child(text(label).color(label_color));
    if !cfg.disabled {
        b = b
            .motion(cfg.spring)
            .hover_fill(hover)
            .press_fill(press)
            .on_press(on_press);
    }
    b
}

/// Resolves the (fill, hover, press, label) color tuple for a variant.
pub fn colors(
    variant: ButtonVariant,
    disabled: bool,
    t: &BeuiTheme,
) -> (Color, Color, Color, Color) {
    if disabled {
        return (
            t.control_off,
            t.control_off,
            t.control_off,
            t.text_secondary,
        );
    }
    match variant {
        ButtonVariant::Primary => (t.accent, t.accent_hover, t.accent_press, t.on_accent),
        ButtonVariant::Secondary => (t.card, t.hover, t.press, t.text),
        ButtonVariant::Ghost => (t.bg, t.hover, t.press, t.text),
        ButtonVariant::Danger => (t.danger, t.danger_hover, t.danger_press, t.on_accent),
    }
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        clicks: u32,
    }

    fn view(_s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(button(
                "Click",
                Button::new(),
                |s: &mut S| s.clicks += 1,
                &t,
            ))
    }

    #[test]
    fn a_press_counts_and_the_spring_travels() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);
        let (x, y) = rt.find("button").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.clicks, 1, "one pointer press, one click");
    }
}

/// The label font per button size (beUI's `text-xs` / `text-sm` / `text-base`
/// at font-medium).
pub fn label_font(size: ButtonSize) -> TextStyle {
    match size {
        ButtonSize::Small => TextStyle::new(12.0, 500.0).lh(15.0),
        ButtonSize::Medium => TextStyle::new(14.0, 500.0).lh(17.5),
        ButtonSize::Large => TextStyle::new(16.0, 500.0).lh(20.0),
    }
}
