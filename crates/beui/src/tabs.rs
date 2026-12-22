//! The beUI `Tabs`, ported from React + Motion to a Rune element builder.
//!
//! beUI's animated tabs slide one shared indicator pill from the old tab to
//! the new one — the Framer `layoutId` trick. Rune mirrors that with
//! [`El::matched`]: the active slot hosts the pill under a shared
//! `"tabs-pill"` id, so re-keying it into another slot flies it across the
//! track (see `examples/matched`). [`El::matched_in_place`] keeps the flight
//! in its destination's paint order — under every label — and
//! [`El::matched_motion`] drives the flight with beUI's spring language
//! instead of a timed curve. The track, slots and label rows follow the
//! upstream segmented-control anatomy: a rounded, clipped track holding an
//! absolute slot row for the pill and an absolute label row for the tabs.

use std::rc::Rc;

use rune::tok::type_;
use rune::{El, Spring, el, row, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Default track width per tab when [`Tabs::width`] is left at zero.
const TAB_WIDTH: f32 = 88.0;
/// Track rim: how far the slot rows sit inside the rounded shell.
const INSET: f32 = 4.0;

/// Knobs for [`tabs`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Tabs {
    options: Vec<String>,
    selected: usize,
    width: f32,
    height: f32,
    spring: Spring,
}

impl Default for Tabs {
    fn default() -> Self {
        Tabs {
            options: Vec::new(),
            selected: 0,
            width: 0.0,
            height: 36.0,
            spring: motion::SPRINGY,
        }
    }
}

impl Tabs {
    /// Tabs with the given labels, none selected yet, on beUI's default spring.
    pub fn new(options: impl IntoIterator<Item = impl Into<String>>) -> Tabs {
        Tabs {
            options: options.into_iter().map(Into::into).collect(),
            ..Tabs::default()
        }
    }

    /// Preselects a tab by index (clamped to the last option).
    pub fn selected(mut self, selected: usize) -> Tabs {
        self.selected = selected;
        self
    }

    /// Sets the track width; the default is 88 points per tab.
    pub fn width(mut self, width: f32) -> Tabs {
        self.width = width;
        self
    }

    /// Sets the track height; the slot rows and the pill scale with it.
    pub fn height(mut self, height: f32) -> Tabs {
        self.height = height;
        self
    }

    /// Overrides the pill-flight spring.
    pub fn spring(mut self, spring: Spring) -> Tabs {
        self.spring = spring;
        self
    }
}

/// Renders a beUI tab bar. `on_select` receives the newly selected tab index —
/// the selection itself is owned by the caller, exactly like an `onChange`
/// handler in the React original.
///
/// ```rust,ignore
/// tabs(Tabs::new(["Overview", "Details"]).selected(s.tab), |s: &mut App, i: usize| s.tab = i, &t)
/// ```
pub fn tabs<S: 'static>(
    cfg: Tabs,
    on_select: impl Fn(&mut S, usize) + 'static,
    t: &BeuiTheme,
) -> El {
    let n = cfg.options.len();
    if n == 0 {
        return el().key("tabs");
    }
    let sel = cfg.selected.min(n - 1);
    let w = if cfg.width > 0.0 {
        cfg.width
    } else {
        TAB_WIDTH * n as f32
    };
    let h = cfg.height.max(28.0);
    let (inner_w, inner_h) = (w - INSET * 2.0, h - INSET * 2.0);
    let on_select = Rc::new(on_select);

    // Background layer: one equal slot per tab; the active slot hosts the
    // shared pill that flies here from wherever it lived last frame.
    let mut bg = row()
        .key("tabs-bg")
        .absolute(INSET, INSET)
        .size(inner_w, inner_h);
    for i in 0..n {
        let mut slot = el().key(format!("slot-{i}")).grow(1.0).h_full();
        if i == sel {
            slot = slot.child(
                el().key(format!("tab-pill-{i}"))
                    .matched("tabs-pill")
                    .matched_in_place()
                    .w_full()
                    .h_full()
                    .radius(7.0)
                    .fill(t.accent)
                    .matched_motion(cfg.spring),
            );
        }
        bg = bg.child(slot);
    }

    // Label layer: the pressable tabs, riding above the flying pill.
    let mut labels = row()
        .key("tabs-labels")
        .absolute(INSET, INSET)
        .size(inner_w, inner_h);
    for (i, option) in cfg.options.iter().enumerate() {
        let active = i == sel;
        let cb = Rc::clone(&on_select);
        labels = labels.child(
            el().key(format!("tab-{i}"))
                .grow(1.0)
                .h_full()
                .center()
                .role("tab")
                .label(option.as_str())
                .checked(active)
                .position_in_set(i + 1, n)
                .on_press(move |s: &mut S| cb(s, i))
                .child(text(option.as_str()).font(type_::LABEL).color(if active {
                    t.on_accent
                } else {
                    t.text_secondary
                })),
        );
    }

    el().key("tabs")
        .role("tablist")
        .label("Tabs")
        .size(w, h)
        .radius(10.0)
        .clip_rounded(10.0)
        .fill(t.control_track)
        .child(bg)
        .child(labels)
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        sel: usize,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(tabs(
                Tabs::new(["Overview", "Details", "Activity"]).selected(s.sel),
                |s: &mut S, i: usize| s.sel = i,
                &t,
            ))
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn pill_of(rt: &Runtime<S>, i: usize) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(format!("tab-pill-{i}").as_str()))
    }

    #[test]
    fn a_tap_moves_the_selection_and_the_pill_flies_across() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);

        let slot0_x = info(&rt, "slot-0").rect[0];
        let slot1 = info(&rt, "slot-1").rect;
        assert!(
            pill_of(&rt, 0).is_some() && pill_of(&rt, 1).is_none(),
            "at rest the pill lives on slot 0"
        );

        let (x, y) = rt.find("tab-1").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.sel, 1, "the tap selects tab 1");
        assert!(
            pill_of(&rt, 0).is_none(),
            "the old pill unmounted from slot 0"
        );

        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
        }
        let mid = pill_of(&rt, 1).expect("the re-keyed pill mounts on slot 1");
        assert!(
            mid.rect[0] > slot0_x + 1.0,
            "it left slot 0: {slot0_x} → {}",
            mid.rect[0]
        );

        for _ in 0..120 {
            rt.frame(1.0 / 60.0);
        }
        let done = pill_of(&rt, 1).unwrap();
        assert!(
            (done.rect[0] - slot1[0]).abs() < 0.5,
            "and lands under tab 1: {} vs {}",
            done.rect[0],
            slot1[0]
        );
        assert!(
            (done.rect[2] - slot1[2]).abs() < 0.5 && (done.rect[3] - slot1[3]).abs() < 0.5,
            "the pill fills its slot: {:?} vs {:?}",
            done.rect,
            slot1
        );
    }

    #[test]
    fn the_track_is_a_tablist_of_equal_thirds_with_tab_roles() {
        let t = crate::theme::theme(false);
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);

        let track = info(&rt, "tabs");
        assert_eq!(track.role, "tablist", "the track announces itself");
        assert!(
            (track.rect[2] - 264.0).abs() < 0.5,
            "auto width is 88 points per tab: {}",
            track.rect[2]
        );
        assert!(
            (track.rect[3] - 36.0).abs() < 0.5,
            "36 points tall by default"
        );

        let (x0, x1, x2) = (
            info(&rt, "slot-0").rect[0],
            info(&rt, "slot-1").rect[0],
            info(&rt, "slot-2").rect[0],
        );
        let step = (264.0 - 8.0) / 3.0;
        assert!(
            (x1 - x0 - step).abs() < 0.5,
            "slots step {step} points: {x0} → {x1}"
        );
        assert!(
            (x2 - x1 - step).abs() < 0.5,
            "and keep stepping: {x1} → {x2}"
        );

        let tab1 = info(&rt, "tab-1");
        assert_eq!(tab1.role, "tab", "each label is a tab");
        assert_eq!(tab1.label.as_deref(), Some("Details"), "labelled by option");

        let pill = info(&rt, "tab-pill-0");
        assert!(
            (pill.rect[2] - step).abs() < 0.5,
            "the pill spans its slot: {}",
            pill.rect[2]
        );
        assert_eq!(pill.fill, t.accent, "the pill wears the accent");
    }
}
