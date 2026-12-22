//! The beUI `Switch`, ported from React + Motion to a Rune element builder.
//!
//! Same anatomy as the upstream hello-app switch (38×22 track, 18px knob,
//! 2px insets), dressed with beUI tokens: accent fill when checked, pill
//! radius, and a springy knob travel.

use rune::{El, Spring, el};

use crate::motion;
use crate::theme::BeuiTheme;

/// Knobs for [`switch`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Switch {
    checked: bool,
    disabled: bool,
    spring: Spring,
}

impl Default for Switch {
    fn default() -> Self {
        Switch {
            checked: false,
            disabled: false,
            spring: motion::SPRINGY,
        }
    }
}

impl Switch {
    /// An off, enabled switch with beUI's default spring.
    pub fn new() -> Switch {
        Switch::default()
    }

    /// Sets the checked state.
    pub fn checked(mut self, checked: bool) -> Switch {
        self.checked = checked;
        self
    }

    /// Disables interaction and mutes the fill.
    pub fn disabled(mut self, disabled: bool) -> Switch {
        self.disabled = disabled;
        self
    }

    /// Overrides the knob-travel spring.
    pub fn spring(mut self, spring: Spring) -> Switch {
        self.spring = spring;
        self
    }
}

/// Renders a beUI switch. `on_toggle` receives the *new* checked value — the
/// flip itself is owned by the component, exactly like an `onChange` callback
/// in the React original.
///
/// ```rust,ignore
/// switch(Switch::new().checked(s.dark), "Dark mode", |s: &mut App, v: bool| s.dark = v, &t)
/// ```
pub fn switch<S: 'static>(
    cfg: Switch,
    label: &str,
    on_toggle: impl Fn(&mut S, bool) + 'static,
    t: &BeuiTheme,
) -> El {
    let (w, h) = (38.0, 22.0);
    let knob = 18.0;
    let inset = 2.0;
    let fill = if cfg.disabled {
        t.control_track
    } else if cfg.checked {
        t.accent
    } else {
        t.control_off
    };
    let knob_x = if cfg.checked { w - knob - inset } else { inset };
    let new_value = !cfg.checked;
    let mut b = el()
        .key("switch")
        .role("switch")
        .label(label)
        .checked(cfg.checked)
        .focusable(!cfg.disabled)
        .size(w, h)
        .radius(h / 2.0)
        .fill(fill)
        .motion(cfg.spring)
        .child(
            el().key("knob")
                .size(knob, knob)
                .radius(knob / 2.0)
                .fill(t.knob)
                .absolute(knob_x, inset),
        );
    if !cfg.disabled {
        b = b.on_press(move |s: &mut S| on_toggle(s, new_value));
    }
    b
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        on: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(switch(
                Switch::new().checked(s.on),
                "Toggle",
                |s: &mut S, v: bool| s.on = v,
                &t,
            ))
    }

    #[test]
    fn a_tap_flips_the_switch_and_the_knob_springs_across() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);
        let knob_x = |rt: &Runtime<S>| rt.presented("knob").unwrap().0[0];
        let off = knob_x(&rt);

        let (x, y) = rt.find("switch").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.on, "the tap flips state");
        let mid = knob_x(&rt);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let on = knob_x(&rt);
        assert!(
            off < mid && mid < on,
            "the knob travels: {off} → {mid} → {on}"
        );
        assert!((on - off - 16.0).abs() < 0.01, "and lands 16 points over");
    }
}
