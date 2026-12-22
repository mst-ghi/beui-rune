//! The beUI `Radio Group`, ported from React + Motion to a Rune element builder.
//!
//! A vertical list of labeled options; the selected row's circle cross-fades to
//! the accent and its inner dot pops in on the shared spring. Each row is one
//! a11y `radio` unit, exactly like the React original's grouped radios.

use std::rc::Rc;

use rune::tok::type_;
use rune::{El, Spring, el, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Knobs for [`radio_group`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct RadioGroup {
    options: Vec<String>,
    selected: usize,
    disabled: bool,
    spring: Spring,
}

impl Default for RadioGroup {
    fn default() -> Self {
        RadioGroup {
            options: Vec::new(),
            selected: 0,
            disabled: false,
            spring: motion::SPRINGY,
        }
    }
}

impl RadioGroup {
    /// An empty group with beUI's default spring; add options with [`RadioGroup::options`].
    pub fn new() -> RadioGroup {
        RadioGroup::default()
    }

    /// Sets the option labels, in order.
    pub fn options(mut self, options: impl IntoIterator<Item = impl Into<String>>) -> RadioGroup {
        self.options = options.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the selected option index (clamped when rendered).
    pub fn selected(mut self, selected: usize) -> RadioGroup {
        self.selected = selected;
        self
    }

    /// Disables interaction and mutes every row.
    pub fn disabled(mut self, disabled: bool) -> RadioGroup {
        self.disabled = disabled;
        self
    }

    /// Overrides the dot-pop and fill spring.
    pub fn spring(mut self, spring: Spring) -> RadioGroup {
        self.spring = spring;
        self
    }
}

/// Renders a beUI radio group. `on_change` receives the newly selected option
/// index — the selection itself is owned by the caller, exactly like an
/// `onChange` handler in the React original.
///
/// ```rust,ignore
/// radio_group(RadioGroup::new().options(["Email", "SMS"]).selected(s.pick), |s: &mut App, i: usize| s.pick = i, &t)
/// ```
pub fn radio_group<S: 'static>(
    cfg: RadioGroup,
    on_change: impl Fn(&mut S, usize) + 'static,
    t: &BeuiTheme,
) -> El {
    let n = cfg.options.len();
    let sel = if n > 0 { cfg.selected.min(n - 1) } else { 0 };
    let on_change = Rc::new(on_change);
    let mut group = el().key("radio-group");
    for (i, option) in cfg.options.iter().enumerate() {
        let border = if cfg.disabled {
            t.separator
        } else if i == sel {
            t.accent
        } else {
            t.control_off
        };
        let mut row =
            el().key(format!("radio-{i}"))
                .role("radio")
                .label(option.as_str())
                .checked(i == sel)
                .radius(9.0)
                .py(3.0)
                .px(2.0)
                .gap(10.0)
                .center_y()
                .child(
                    el().key(format!("circle-{i}"))
                        .size(18.0, 18.0)
                        .radius(9.0)
                        .fill(t.card)
                        .border(1.5, border)
                        .motion(cfg.spring)
                        .child(
                            el().key(format!("dot-{i}"))
                                .size(8.0, 8.0)
                                .radius(4.0)
                                .fill(t.accent)
                                .scale(if i == sel { 1.0 } else { 0.0 })
                                .scale_motion(cfg.spring)
                                .absolute(5.0, 5.0),
                        ),
                )
                .child(text(option.as_str()).font(type_::LABEL).color(
                    if cfg.disabled || i != sel {
                        t.text_secondary
                    } else {
                        t.text
                    },
                ));
        if !cfg.disabled {
            let cb = Rc::clone(&on_change);
            row = row
                .hover_fill(t.hover)
                .press_fill(t.press)
                .on_press(move |s: &mut S| cb(s, i));
        }
        group = group.child(row);
    }
    group
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        pick: usize,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(radio_group(
                RadioGroup::new()
                    .options(["Email", "SMS", "Push"])
                    .selected(s.pick),
                |s: &mut S, i: usize| s.pick = i,
                &t,
            ))
    }

    #[test]
    fn a_tap_moves_the_selection_and_the_dot_pops_in() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);
        let dot_w = |rt: &Runtime<S>, key: &str| rt.presented(key).map(|r| r.0[2]).unwrap_or(0.0);
        let old_before = dot_w(&rt, "dot-0");
        let new_before = dot_w(&rt, "dot-2");

        let (x, y) = rt.find("radio-2").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.pick, 2, "the tap selects option 2");
        let new_mid = dot_w(&rt, "dot-2");
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let old_after = dot_w(&rt, "dot-0");
        let new_after = dot_w(&rt, "dot-2");
        assert!(
            old_after < old_before,
            "the old dot collapses: {old_before} → {old_after}"
        );
        assert!(
            new_before < new_mid && new_mid < new_after,
            "the new dot pops in: {new_before} → {new_mid} → {new_after}"
        );
        assert!(
            (new_after - 8.0).abs() < 0.01,
            "and lands 8 points wide: {new_after}"
        );
    }
}
