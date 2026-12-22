//! The beUI `Avatar` and `Avatar Group`, ported from React + Motion to a
//! Rune element builder.
//!
//! beUI stacks its avatars with a negative overlap — each disc pulls itself a
//! few points over its neighbour, separated by a ring painted in the page's
//! background colour — and the hovered avatar pops out over its siblings,
//! exactly like the React original's `z-index` lift on `:hover`. Rune mirrors
//! that with negative margins (`El::ml`) for the overlap and `El::paint_order`
//! for the lift, while the pop itself scales on a spring via `El::hover_scale`
//! (paint-only, zero view commits) and the *lift* rides the caller's state
//! through `El::on_hover_change`, the `onMouseEnter`/`onMouseLeave` equivalent.

use rune::tok::type_;
use rune::{Color, El, Spring, TextStyle, Tx, el, hex, row, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// beUI avatar disc palette: (fill, initials) pairs. Provisional — to be
/// matched pixel-exact with the beUI.dev palette like every other hex here.
const PALETTE: [(&str, &str); 8] = [
    ("#e0e7ff", "#4338ca"), // indigo
    ("#fce7f3", "#9d174d"), // pink
    ("#d1fae5", "#065f46"), // emerald
    ("#fef3c7", "#92400e"), // amber
    ("#dbeafe", "#1e40af"), // blue
    ("#ffedd5", "#9a3412"), // orange
    ("#ede9fe", "#5b21b6"), // violet
    ("#fee2e2", "#991b1b"), // red
];

/// How far the hovered avatar pops out of the stack.
const POP_SCALE: f32 = 1.12;

fn c(s: &str) -> Color {
    hex(s).unwrap_or_else(|| panic!("invalid color constant: {s}"))
}

/// One avatar: initials on a coloured disc.
#[derive(Clone, Debug)]
pub struct Avatar {
    initial: String,
    hue: usize,
}

impl Avatar {
    /// An avatar carrying the given initials on the first palette colour.
    pub fn new(initial: impl Into<String>) -> Avatar {
        Avatar {
            initial: initial.into(),
            hue: 0,
        }
    }

    /// Picks a palette colour by index (wraps around the 8-colour ramp).
    pub fn hue(mut self, hue: usize) -> Avatar {
        self.hue = hue;
        self
    }
}

/// Knobs for [`avatar_group`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct AvatarGroup {
    members: Vec<Avatar>,
    size: f32,
    overlap: f32,
    max: usize,
    pop: bool,
    spring: Spring,
}

impl AvatarGroup {
    /// A 28 pt, 4-visible, overlapping stack that pops on hover, with beUI's
    /// quick hover spring.
    pub fn new(members: impl IntoIterator<Item = Avatar>) -> AvatarGroup {
        AvatarGroup {
            members: members.into_iter().collect(),
            size: 28.0,
            overlap: 8.0,
            max: 4,
            pop: true,
            spring: motion::QUICK,
        }
    }

    /// Sets the disc diameter; the initials and the separating ring scale with it.
    pub fn size(mut self, size: f32) -> AvatarGroup {
        self.size = size;
        self
    }

    /// Sets how far each avatar pulls over its neighbour, in points.
    pub fn overlap(mut self, overlap: f32) -> AvatarGroup {
        self.overlap = overlap;
        self
    }

    /// Shows at most `max` avatars before a `+N` chip; `0` shows everyone.
    pub fn max(mut self, max: usize) -> AvatarGroup {
        self.max = max;
        self
    }

    /// Enables (or turns off) the hover pop-out.
    pub fn pop(mut self, pop: bool) -> AvatarGroup {
        self.pop = pop;
        self
    }

    /// Overrides the pop spring.
    pub fn spring(mut self, spring: Spring) -> AvatarGroup {
        self.spring = spring;
        self
    }
}

/// Renders a beUI avatar group. `hovered` is the caller's view of which avatar
/// the pointer is over — `Some(index)` lifts that avatar over its siblings via
/// `paint_order`; `on_hover` receives `Some(index)` when the pointer enters an
/// avatar and `None` when it leaves, so pass a closure that stores it in your
/// state just like the React original's hover handlers.
///
/// ```rust,ignore
/// avatar_group(
///     AvatarGroup::new([Avatar::new("AB"), Avatar::new("CD").hue(1)]),
///     s.hovered_avatar,
///     |s: &mut App, i: Option<usize>| s.hovered_avatar = i,
///     &t,
/// )
/// ```
pub fn avatar_group<S: 'static>(
    cfg: AvatarGroup,
    hovered: Option<usize>,
    on_hover: impl Fn(&mut S, Option<usize>) + 'static,
    t: &BeuiTheme,
) -> El {
    let size = if cfg.size.is_finite() {
        cfg.size.max(16.0)
    } else {
        28.0
    };
    let overlap = cfg.overlap.clamp(0.0, size * 0.6);
    let ring = (size * 0.08).max(1.5);
    let font = size * 0.36;
    let weight = 600.0;

    let shown = if cfg.max > 0 {
        cfg.max.min(cfg.members.len())
    } else {
        cfg.members.len()
    };
    let overflow = cfg.members.len().saturating_sub(shown);
    let on_hover = std::rc::Rc::new(on_hover);

    let mut group = row()
        .key("group")
        .role("group")
        .label("Members")
        .gap(0.0)
        .center_y();

    for (i, member) in cfg.members.iter().take(shown).enumerate() {
        let (bg, fg) = PALETTE[member.hue % PALETTE.len()];
        let initial = member.initial.clone();
        let mut disc = el()
            .key(format!("av-{i}"))
            .role("image")
            .label(initial.clone())
            .size(size, size)
            .radius(size / 2.0)
            .fill(c(bg))
            .center()
            .border(ring, t.bg)
            .motion(cfg.spring)
            .child(
                text(initial.clone())
                    .font(TextStyle {
                        size: font,
                        weight,
                        line_height: font,
                        tracking: 0.0,
                        ..type_::LABEL
                    })
                    .color(c(fg)),
            );
        if i > 0 {
            disc = disc.ml(-overlap);
        }
        if hovered == Some(i) {
            disc = disc.paint_order(1);
        }
        if cfg.pop {
            disc = disc
                .hover_scale(POP_SCALE)
                .hover_motion(cfg.spring, cfg.spring);
        }
        let lift = {
            let on_hover = on_hover.clone();
            move |s: &mut S, entered: bool, _: &mut Tx| {
                on_hover(s, if entered { Some(i) } else { None });
            }
        };
        disc = disc.on_hover_change(lift);
        group = group.child(disc);
    }

    if overflow > 0 {
        let more = format!("+{overflow}");
        group = group.child(
            el().key("more")
                .role("text")
                .label(format!("{overflow} more"))
                .size(size, size)
                .radius(size / 2.0)
                .fill(t.control_track)
                .center()
                .border(ring, t.bg)
                .ml(-overlap)
                .child(
                    text(more)
                        .font(TextStyle {
                            size: font,
                            weight,
                            line_height: font,
                            tracking: 0.0,
                            ..type_::LABEL
                        })
                        .color(t.text_secondary),
                ),
        );
    }

    group
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        hovered: Option<usize>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(avatar_group(
                AvatarGroup::new([
                    Avatar::new("AB"),
                    Avatar::new("CD").hue(1),
                    Avatar::new("EF").hue(2),
                ]),
                s.hovered,
                |s: &mut S, i: Option<usize>| s.hovered = i,
                &t,
            ))
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        rt.presented(key).unwrap().0
    }

    #[test]
    fn avatars_overlap_by_the_negative_margin() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);

        let (x0, x1, x2) = (
            rect(&rt, "av-0")[0],
            rect(&rt, "av-1")[0],
            rect(&rt, "av-2")[0],
        );
        let step = 28.0 - 8.0; // size − overlap
        assert!(
            (x1 - x0 - step).abs() < 0.5,
            "discs step {step} points: {x0} → {x1}"
        );
        assert!(
            (x2 - x1 - step).abs() < 0.5,
            "and keep stepping: {x1} → {x2}"
        );

        let group_w = rect(&rt, "group")[2];
        let stacked = 3.0 * 28.0 - 2.0 * 8.0;
        assert!(
            (group_w - stacked).abs() < 0.5,
            "the stack compresses to {stacked} points, got {group_w}"
        );

        let m1 = info(&rt, "av-1").margin;
        assert!(
            (m1[0] + 8.0).abs() < 0.01,
            "the second disc authors ml(-8): {m1:?}"
        );
        let m0 = info(&rt, "av-0").margin;
        assert_eq!(m0[0], 0.0, "the first disc keeps its own margin");
    }

    #[test]
    fn hovering_pops_the_avatar_and_lifts_it_over_siblings() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);

        let scale = |rt: &Runtime<S>, key: &str| info(rt, key).scale;
        assert!(
            (scale(&rt, "av-1") - 1.0).abs() < 0.01,
            "at rest every disc is unscaled"
        );

        // Land the pointer on the middle avatar.
        let (x, y) = rt.find("av-1").unwrap();
        rt.pointer_move(x, y);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.hovered, Some(1), "enter reports the hovered index");

        let mid = scale(&rt, "av-1");
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let popped = scale(&rt, "av-1");
        assert!(mid > 1.0 && mid < POP_SCALE, "the pop travels: {mid}");
        assert!(
            (popped - POP_SCALE).abs() < 0.02,
            "and lands at {POP_SCALE}, got {popped}"
        );
        assert!(
            (scale(&rt, "av-0") - 1.0).abs() < 0.01,
            "its neighbours stay put"
        );

        // Sweep the pointer off the stack.
        rt.pointer_move(5.0, 5.0);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.hovered, None, "leave clears the hovered index");
        assert!(
            (scale(&rt, "av-1") - 1.0).abs() < 0.02,
            "the pop springs back"
        );
    }

    #[test]
    fn the_overflow_chip_shows_how_many_are_hidden() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let view_more = move |s: &S, _: &mut Cx<S>| {
            let t = crate::theme::theme(false);
            let members = [
                Avatar::new("AB"),
                Avatar::new("CD").hue(1),
                Avatar::new("EF").hue(2),
                Avatar::new("GH").hue(3),
                Avatar::new("IJ").hue(4),
            ];
            col()
                .w_full()
                .h_full()
                .center()
                .fill(t.bg)
                .child(avatar_group(
                    AvatarGroup::new(members).max(3),
                    s.hovered,
                    |_: &mut S, _: Option<usize>| {},
                    &t,
                ))
        };
        let view_more: fn(&S, &mut Cx<S>) -> El = view_more;
        let mut rt = Runtime::new(S::default(), view_more, (320.0, 200.0), env);
        rt.frame(0.0);

        assert!(rt.presented("av-2").is_some(), "three discs are shown");
        assert!(rt.presented("av-3").is_none(), "the fourth is folded away");
        let chip = info(&rt, "more");
        assert_eq!(
            chip.label.as_deref(),
            Some("2 more"),
            "the chip names the overflow"
        );
        let m = chip.margin;
        assert!(
            (m[0] + 8.0).abs() < 0.01,
            "the chip overlaps the stack too: {m:?}"
        );
    }
}
