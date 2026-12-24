//! The beUI `Checkbox`, ported from React + Motion to a Rune element builder.
//!
//! A 20×20 rounded square whose fill cross-fades to the accent when checked,
//! with a two-stroke check mark that pops in on the same spring. The mark is
//! two rounded bars rotated ±45°, so it stays crisp at any scale without
//! needing an icon font.

use rune::{El, Spring, el};

use crate::motion;
use crate::theme::BeuiTheme;

/// Stroke width of the check mark.
const MARK_THICKNESS: f32 = 2.2;

/// Knobs for [`checkbox`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Checkbox {
    checked: bool,
    /// Partly-on: some of what this box controls is selected (beUI's
    /// `indeterminate`, announced as mixed and drawn as a dash).
    indeterminate: bool,
    disabled: bool,
    spring: Spring,
}

impl Default for Checkbox {
    fn default() -> Self {
        Checkbox {
            checked: false,
            indeterminate: false,
            disabled: false,
            spring: motion::SPRINGY,
        }
    }
}

impl Checkbox {
    /// An unchecked, enabled checkbox with beUI's default spring.
    pub fn new() -> Checkbox {
        Checkbox::default()
    }

    /// Sets the checked state.
    pub fn checked(mut self, checked: bool) -> Checkbox {
        self.checked = checked;
        self
    }

    /// Shows a dash for a partly selected group and announces mixed (beUI's
    /// `indeterminate`); pressing still reports `!checked`.
    pub fn indeterminate(mut self, indeterminate: bool) -> Checkbox {
        self.indeterminate = indeterminate;
        self
    }

    /// Disables interaction and mutes the box.
    pub fn disabled(mut self, disabled: bool) -> Checkbox {
        self.disabled = disabled;
        self
    }

    /// Overrides the fill and mark-pop spring.
    pub fn spring(mut self, spring: Spring) -> Checkbox {
        self.spring = spring;
        self
    }
}

/// Renders a beUI checkbox. `on_change` receives the *new* checked value — the
/// toggle itself is owned by the component, exactly like an `onChange`
/// callback in the React original. The `label` feeds accessibility only; wrap
/// the checkbox and your own `text` in a `row` for a visible label.
///
/// ```rust,ignore
/// checkbox(Checkbox::new().checked(s.done), "Ship it", |s: &mut App, v: bool| s.done = v, &t)
/// ```
pub fn checkbox<S: 'static>(
    cfg: Checkbox,
    label: &str,
    on_change: impl Fn(&mut S, bool) + 'static,
    t: &BeuiTheme,
) -> El {
    let (size, radius) = (20.0, 6.0);
    let (fill, hover, press, border, mark) = colors(cfg.checked, cfg.disabled, t);
    let new_value = !cfg.checked;
    let mut box_el = el()
        .key("checkbox")
        .role("checkbox")
        .label(label)
        .checked(cfg.checked)
        .focusable(!cfg.disabled)
        .size(size, size)
        .radius(radius)
        .fill(fill)
        .border(1.5, border)
        .motion(cfg.spring)
        .hover_fill(hover)
        .press_fill(press);
    if cfg.indeterminate {
        box_el = box_el.checked_mixed();
    }
    box_el = box_el.child(
        el().key("check")
            .size(size, size)
            .scale(if cfg.checked || cfg.indeterminate {
                1.0
            } else {
                0.0
            })
            .scale_motion(cfg.spring)
            .child(if cfg.indeterminate {
                // beUI's INDETERMINATE_PATH: one dash across the middle.
                mark_bar(12.0, 0.0, 4.0, 8.9, mark).key("check-dash")
            } else {
                el().key("check-mark")
                    .size(size, size)
                    .child(mark_bar(
                        5.0,
                        std::f32::consts::FRAC_PI_4,
                        4.25,
                        11.15,
                        mark,
                    ))
                    .child(mark_bar(
                        9.2,
                        -std::f32::consts::FRAC_PI_4,
                        7.15,
                        9.65,
                        mark,
                    ))
            }),
    );
    if cfg.disabled {
        box_el
    } else {
        box_el.on_press(move |s: &mut S| on_change(s, new_value))
    }
}

/// One rounded stroke of the check mark, rotated about its own centre.
fn mark_bar(len: f32, angle: f32, x: f32, y: f32, color: rune::Color) -> El {
    el().size(len, MARK_THICKNESS)
        .radius(MARK_THICKNESS / 2.0)
        .fill(color)
        .rotate(angle)
        .absolute(x, y)
}

/// Resolves (fill, hover, press, border, mark) for the current state.
fn colors(
    checked: bool,
    disabled: bool,
    t: &BeuiTheme,
) -> (
    rune::Color,
    rune::Color,
    rune::Color,
    rune::Color,
    rune::Color,
) {
    if disabled {
        (
            t.control_track,
            t.control_track,
            t.control_track,
            t.separator,
            t.text_secondary,
        )
    } else if checked {
        (
            t.accent,
            t.accent_hover,
            t.accent_press,
            t.accent,
            t.on_accent,
        )
    } else {
        (t.card, t.hover, t.press, t.control_off, t.on_accent)
    }
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        done: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(checkbox(
                Checkbox::new().checked(s.done),
                "Ship it",
                |s: &mut S, v: bool| s.done = v,
                &t,
            ))
    }

    #[test]
    fn a_tap_checks_the_box_and_the_mark_pops_in() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);
        let mark_w = |rt: &Runtime<S>| rt.presented("check").map(|r| r.0[2]).unwrap_or(0.0);
        let before = mark_w(&rt);

        let (x, y) = rt.find("checkbox").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.done, "the tap checks the box");
        let mid = mark_w(&rt);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let after = mark_w(&rt);
        assert!(
            before < mid && mid < after,
            "the mark pops in: {before} → {mid} → {after}"
        );
        assert!(after > 8.0, "the mark ends visible: {after}");
    }
}
