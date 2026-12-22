//! The beUI `Badge`, ported from React + Motion to a Rune element builder.
//!
//! A small pill that carries a label (and optionally a status dot). The pill
//! animates its own layout on beUI's spring, so a label that gets longer —
//! "9" → "10" on a counter — grows the pill instead of snapping it wider.

use rune::tok::type_;
use rune::{El, Spring, el, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Visual weight of the pill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeVariant {
    /// Accent fill — attention-grabbing statuses.
    #[default]
    Accent,
    /// Card fill with an accent dot — neutral metadata.
    Neutral,
    /// Destructive fill — errors and failures.
    Danger,
}

/// Knobs for [`badge`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Badge {
    label: String,
    variant: BadgeVariant,
    dot: bool,
    spring: Spring,
}

impl Badge {
    /// An accent pill with the given label and beUI's snappy badge spring.
    pub fn new(label: impl Into<String>) -> Badge {
        Badge {
            label: label.into(),
            variant: BadgeVariant::Accent,
            dot: false,
            spring: motion::QUICK,
        }
    }

    /// Sets the visual weight.
    pub fn variant(mut self, variant: BadgeVariant) -> Badge {
        self.variant = variant;
        self
    }

    /// Prepends a small status dot to the label.
    pub fn dot(mut self, dot: bool) -> Badge {
        self.dot = dot;
        self
    }

    /// Overrides the resize spring.
    pub fn spring(mut self, spring: Spring) -> Badge {
        self.spring = spring;
        self
    }
}

/// Renders a beUI badge. The label is plain content — pass `s.count.to_string()`
/// and the pill springs wider as the number grows, the way the React original
/// animates a counter badge.
///
/// ```rust,ignore
/// badge(Badge::new(s.unread.to_string()).dot(true), &t)
/// ```
pub fn badge(cfg: Badge, t: &BeuiTheme) -> El {
    let (fill, text_color, dot_color) = colors(cfg.variant, t);
    el().key("badge")
        .role("status")
        .radius(11.0)
        .py(3.0)
        .px(9.0)
        .fill(fill)
        .motion(cfg.spring)
        .child({
            let mut row = el().gap(6.0).center_y();
            if cfg.dot {
                row = row.child(el().size(6.0, 6.0).radius(3.0).fill(dot_color));
            }
            row.child(text(cfg.label).font(type_::LABEL).color(text_color))
        })
}

/// Resolves (fill, text, dot) for the variant.
fn colors(variant: BadgeVariant, t: &BeuiTheme) -> (rune::Color, rune::Color, rune::Color) {
    match variant {
        BadgeVariant::Accent => (t.accent, t.on_accent, t.on_accent),
        BadgeVariant::Neutral => (t.card, t.text_secondary, t.accent),
        BadgeVariant::Danger => (t.danger, t.on_accent, t.on_accent),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Button, button};
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        count: u32,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(button("Add", Button::new(), |s: &mut S| s.count += 1, &t))
            .child(badge(
                Badge::new(if s.count == 0 {
                    "9".to_string()
                } else {
                    format!("{}", 9 + s.count)
                }),
                &t,
            ))
    }

    #[test]
    fn a_count_change_springs_the_pill_wider() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);
        let pill_w = |rt: &Runtime<S>| rt.presented("badge").unwrap().0[2];
        let before = pill_w(&rt);

        let (x, y) = rt.find("button").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        let mid = pill_w(&rt);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        let after = pill_w(&rt);
        assert!(
            before < mid && mid < after,
            "the pill grows smoothly: {before} → {mid} → {after}"
        );
        assert!(after > before, "and lands wider: {before} → {after}");
    }
}
