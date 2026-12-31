//! The beUI `Expandable Control` pair (beui.dev's motion/expandable-control:
//! `ExpandableButton` + `ExpandableChip`), ported from React + Motion to Rune
//! element builders.
//!
//! beUI ships two one-shot disclosure controls around a shared recipe — the
//! Motion Patterns "layout continuity" pair: the surface keeps its identity
//! while its footprint changes, the pill's width gliding on one spring
//! (stiffness 220 / damping 17 / mass 0.85 — ω = √(220/0.85) ≈ 16.0880 rad/s,
//! ζ = 17 / 2√(220·0.85) ≈ 0.6216, duration 2π/(ω√(1−ζ²)) ≈ 0.4986 s, bounce
//! 1/ζ − 1 ≈ 0.6088) while the revealed content crossfades under a 4 px blur
//! (`opacity 0 / blur(4px)` ↔ `1 / 0`, beUI's `CONTINUITY_LABEL` variants)
//! and the press squashes to 0.97 on the same spring.
//!
//! The `ExpandableButton` is a 44 pt pill: an always-visible 36 pt icon slot
//! and a label that mounts when expanded (beUI's `AnimatePresence
//! mode="popLayout"` — the outgoing layer leaves flow at once, so the pill's
//! width glide is the only thing animating the shell's size). The
//! `ExpandableChip` is a 40 pt chip: the label button plus an action slot
//! that stretches 0 ↔ 32 pt — beUI animates the span's `w-0`/`w-8` width
//! class through the same spring, the port restates it as
//! [`El::animated_width`] (the declarative relayout path, mid-flight
//! retargets included) with the action's keyed layer crossfading inside the
//! clip. Running the action collapses the chip and re-focuses the trigger
//! (beUI's `collapseOnAction`), a press on either control reports
//! `aria-expanded` through [`El::expanded`], and the chip's
//! `has-[:focus-visible]` ring rides [`El::focus_visible_within_ring`].
//!
//! The caller owns the state (the collection's controlled-value answer): the
//! config carries `expanded` and every change routes back through
//! `on_change` — beUI's uncontrolled `defaultExpanded` mode collapses into
//! the caller's own store, the value *is* theirs. Reduce Motion lands
//! everything at once: no width glide (the footprint snaps), no label flight
//! (beUI's `duration: 0` transition), no press squash.
//!
//! Deferred from beUI's API with a note: the button's `onClick`
//! `preventDefault` veto (the toggle is the press handler — veto composes at
//! the call site by not flipping the state), the `type`/`className`/
//! `labelClassName`/`actionClassName` styling knobs (caller builder
//! chaining), the action icon's `hover:text-foreground` (Rune has no
//! hover-text lane — the static tone carries the read, the action-swap
//! port's note), and the bell/cross glyphs rebuilt from bars and rings (no
//! font glyphs — the alert's icon idiom) so the caller's `icon` slot is an
//! [`El`] and [`bell_icon`]/[`cross_icon`] stand in for the lucide defaults.

use std::rc::Rc;

type OnToggle<S> = Rc<dyn Fn(&mut S, bool) + 'static>;

use rune::tok::type_;
use rune::{El, Spring, TextStyle, Transition, Tx, el, row, text};

use crate::theme::BeuiTheme;

/// The pill's height (`h-11`) and its icon slot (`size-9`).
const BTN_H: f32 = 44.0;
const BTN_ICON: f32 = 36.0;
/// The chip's height (`h-10`) and its action slot (`w-8`).
const CHIP_H: f32 = 40.0;
const CHIP_ACTION_W: f32 = 32.0;
/// Shared paddings (`p-1` on the pill, `pl-3` / `pr-3` / `pr-1` on the chip).
const PAD: f32 = 4.0;
const CHIP_PL: f32 = 12.0;
const CHIP_PR: f32 = 12.0;
const CHIP_PR_OPEN: f32 = 4.0;
/// The revealed label's inner padding (`pr-3`).
const LABEL_PR: f32 = 12.0;
/// The press squash (`whileTap { scale: 0.97 }` on both controls).
const PRESS_SQUASH: f32 = 0.97;
/// The crossfade's blur (`blur(4px)` — beUI's `CONTINUITY_LABEL`).
const LABEL_BLUR: f32 = 4.0;

/// The label font (`text-sm font-medium`).
const FONT: TextStyle = TextStyle {
    size: 14.0,
    weight: 500.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};

/// The layout-continuity spring (beUI's `CONTINUITY_SPRING`: stiffness 220 /
/// damping 17 / mass 0.85 — "the surface keeps its identity while its
/// footprint changes") resolved to Rune's perceptual spring: ω = √(k/m) ≈
/// 16.0880 rad/s, ζ = c / 2√(km) ≈ 0.6216, duration 2π/(ω·√(1−ζ²)) ≈
/// 0.4986 s, bounce 1/ζ − 1 ≈ 0.6088.
const CONTINUITY: Spring = Spring::new(0.4986, 0.6088);

// ── the button ──────────────────────────────────────────────────────────────

/// The expandable button's knobs (beUI's `ExpandableButtonProps`, minus the
/// styling knobs — see the module notes).
#[derive(Clone)]
pub struct ExpandableButton {
    /// The element key.
    key: String,
    /// The always-visible icon (beUI's `icon`, required).
    icon: El,
    /// The label revealed when expanded; a string also names the button
    /// (beUI's `label` + the `aria-label` fallback).
    label: String,
    /// Whether the label is revealed (beUI's controlled `expanded` — the
    /// caller owns it and mirrors every change through `on_change`).
    expanded: bool,
    /// Disables the control (beUI's `disabled`).
    disabled: bool,
    /// beUI's `useReducedMotion` branch: the footprint snaps, the label
    /// swaps without a flight, the press squash never arms.
    reduce_motion: bool,
}

impl ExpandableButton {
    /// A collapsed, enabled button with the given icon and label.
    pub fn new(icon: El, label: impl Into<String>) -> ExpandableButton {
        ExpandableButton {
            key: "expandable".to_string(),
            icon,
            label: label.into(),
            expanded: false,
            disabled: false,
            reduce_motion: false,
        }
    }

    /// Sets the element key.
    pub fn key(mut self, key: impl Into<String>) -> ExpandableButton {
        self.key = key.into();
        self
    }

    /// Sets whether the label is revealed (beUI's controlled `expanded`).
    pub fn expanded(mut self, yes: bool) -> ExpandableButton {
        self.expanded = yes;
        self
    }

    /// Disables the control (beUI's `disabled`).
    pub fn disabled(mut self, yes: bool) -> ExpandableButton {
        self.disabled = yes;
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> ExpandableButton {
        self.reduce_motion = yes;
        self
    }
}

/// Renders a beUI expandable button: the 44 pt pill whose width glides on
/// the continuity spring as the label mounts and unmounts, the icon slot
/// holding steady, the label crossfading under a 4 px blur. `on_change`
/// receives the next expanded state (beUI's `onExpandedChange`).
///
/// ```rust,ignore
/// struct App { open: bool }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     let t = beui::theme(false);
///     beui::expandable_button(
///         beui::ExpandableButton::new(beui::bell_icon("notif-bell", t.text), "Notifications")
///             .expanded(s.open),
///         |s: &mut App, open| s.open = open,
///         &t,
///     )
/// }
/// ```
pub fn expandable_button<S: 'static>(
    cfg: ExpandableButton,
    on_change: impl Fn(&mut S, bool) + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let reduce = cfg.reduce_motion;
    let expanded = cfg.expanded;
    let disabled = cfg.disabled;

    // The toggle (beUI's handleClick — the veto composes at the call site).
    let on_change = shared_change(on_change);
    let toggle = {
        let on_change = Rc::clone(&on_change);
        let next = !expanded;
        move |s: &mut S| on_change(s, next)
    };

    // The shell: the pill whose width glides with its content (beUI's
    // `layout` spans on the continuity spring), the inset focus ring.
    let mut shell = row()
        .key(key.clone())
        .role("button")
        .label(cfg.label.clone())
        .expanded(expanded)
        .h(BTN_H)
        .radius(BTN_H / 2.0)
        .items_center()
        .px(PAD)
        .py(PAD)
        .border(1.0, t.card_border)
        .focus_visible_within_ring(2.0, -2.0, t.text_secondary)
        .focusable(!disabled)
        .child(
            // The icon slot (`layout="position"`: it holds while the pill
            // grows — the row's first child never shifts).
            el().key(format!("{key}.icon"))
                .a11y_hidden()
                .size(BTN_ICON, BTN_ICON)
                .center()
                .child(cfg.icon),
        );
    if !reduce {
        shell = shell.motion(CONTINUITY);
    }
    if disabled {
        shell = shell.disabled(true).opacity(0.5);
    } else if !reduce {
        shell = shell
            .press_scale(PRESS_SQUASH)
            .press_motion(CONTINUITY, CONTINUITY)
            .on_press(toggle);
    } else {
        shell = shell.on_press(toggle);
    }

    // The revealed label (beUI's popLayout layer): keyed so a change
    // re-plays the crossfade, a11y-hidden (the button's name carries the
    // read), the opacity-0 flight under the 4 px blur on the continuity
    // spring. Reduce motion mounts it without a flight.
    if expanded {
        let mut layer = el()
            .key(format!("{key}.label"))
            .a11y_hidden()
            .pr(LABEL_PR)
            .child(text(cfg.label).font(FONT).color(t.text));
        layer = if reduce {
            layer.transition(Transition::none())
        } else {
            layer
                .transition(Transition::blur(LABEL_BLUR))
                .transition_motion(CONTINUITY, CONTINUITY)
        };
        shell = shell.child(layer);
    }
    shell
}

// ── the chip ────────────────────────────────────────────────────────────────

/// The expandable chip's knobs (beUI's `ExpandableChipProps`, minus the
/// styling knobs — see the module notes).
#[derive(Clone)]
pub struct ExpandableChip {
    /// The element key.
    key: String,
    /// The chip text; pressing it toggles the action (beUI's `label`).
    label: String,
    /// The icon for the revealed action button (beUI's `actionIcon`).
    action_icon: El,
    /// The action button's accessible name (beUI's `actionLabel`).
    action_label: String,
    /// Whether the action is revealed (beUI's controlled `expanded` — the
    /// caller owns it and mirrors every change through `on_change`).
    expanded: bool,
    /// Collapse and return focus to the chip after the action runs (beUI's
    /// `collapseOnAction`, default true).
    collapse_on_action: bool,
    /// Disable both the chip and its action (beUI's `disabled`).
    disabled: bool,
    /// beUI's `useReducedMotion` branch: the footprint snaps, the action
    /// swaps without a flight, the press squash never arms.
    reduce_motion: bool,
}

impl ExpandableChip {
    /// A collapsed, enabled chip with the given label and action.
    pub fn new(
        label: impl Into<String>,
        action_icon: El,
        action_label: impl Into<String>,
    ) -> ExpandableChip {
        ExpandableChip {
            key: "chip".to_string(),
            label: label.into(),
            action_icon,
            action_label: action_label.into(),
            expanded: false,
            collapse_on_action: true,
            disabled: false,
            reduce_motion: false,
        }
    }

    /// Sets the element key.
    pub fn key(mut self, key: impl Into<String>) -> ExpandableChip {
        self.key = key.into();
        self
    }

    /// Sets whether the action is revealed (beUI's controlled `expanded`).
    pub fn expanded(mut self, yes: bool) -> ExpandableChip {
        self.expanded = yes;
        self
    }

    /// Sets whether the action collapses the chip (beUI's
    /// `collapseOnAction`).
    pub fn collapse_on_action(mut self, yes: bool) -> ExpandableChip {
        self.collapse_on_action = yes;
        self
    }

    /// Disables both the chip and its action (beUI's `disabled`).
    pub fn disabled(mut self, yes: bool) -> ExpandableChip {
        self.disabled = yes;
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> ExpandableChip {
        self.reduce_motion = yes;
        self
    }
}

/// Renders a beUI expandable chip: the 40 pt chip whose action slot
/// stretches 0 ↔ 32 pt on the continuity spring, the label button toggling
/// and the action button running its action (then collapsing the chip and
/// re-focusing the trigger, beUI's `collapseOnAction`). `on_change`
/// receives the next expanded state; `on_action` runs when the revealed
/// action is pressed.
///
/// ```rust,ignore
/// struct App { open: bool }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     let t = beui::theme(false);
///     beui::expandable_chip(
///         beui::ExpandableChip::new(
///             "React",
///             beui::cross_icon("chip-x", t.text_secondary),
///             "Remove React",
///         )
///         .expanded(s.open),
///         |s: &mut App, open| s.open = open,
///         |s: &mut App| s.removed = true,
///         &t,
///     )
/// }
/// ```
pub fn expandable_chip<S: 'static>(
    cfg: ExpandableChip,
    on_change: impl Fn(&mut S, bool) + 'static,
    on_action: impl Fn(&mut S) + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let reduce = cfg.reduce_motion;
    let expanded = cfg.expanded;
    let disabled = cfg.disabled;
    let on_change = shared_change(on_change);

    // The toggle (beUI's `onClick` on the label button).
    let toggle = {
        let on_change = Rc::clone(&on_change);
        let next = !expanded;
        move |s: &mut S| on_change(s, next)
    };

    // The action (beUI's `handleAction`): run, then collapse and return
    // focus to the trigger — the pointer path's focus lands without the
    // ring (beUI's `.focus()` after a click).
    let trigger_key = format!("{key}.trigger");
    let run_action = {
        let on_change = Rc::clone(&on_change);
        let on_action = Rc::new(on_action);
        let collapse = cfg.collapse_on_action;
        let trigger_key = trigger_key.clone();
        move |s: &mut S, tx: &mut Tx| {
            on_action(s);
            if collapse {
                on_change(s, false);
                tx.focus(trigger_key.clone(), false);
            }
        }
    };

    // The shell: the chip whose footprint glides as the action slot
    // stretches (beUI's `layout` div), the whole-chip focus ring (beUI's
    // `has-[:focus-visible]`).
    let mut shell = row()
        .key(key.clone())
        .h(CHIP_H)
        .radius(CHIP_H / 2.0)
        .items_center()
        .border(1.0, t.card_border)
        .focus_visible_within_ring(2.0, -2.0, t.text_secondary);
    if !reduce {
        shell = shell.motion(CONTINUITY);
    }

    // The label button (`layout="position"`: it holds while the chip
    // grows; the padding trades `pr-3` for `pr-1` when the action shows).
    let mut trigger = el()
        .key(trigger_key)
        .role("button")
        .expanded(expanded)
        .h(CHIP_H)
        .items_center()
        .pl(CHIP_PL)
        .pr(if expanded { CHIP_PR_OPEN } else { CHIP_PR })
        .focusable(!disabled)
        .child(text(cfg.label.clone()).font(FONT).color(t.text));
    if disabled {
        trigger = trigger.disabled(true).opacity(0.5);
    } else {
        if !reduce {
            trigger = trigger
                .press_scale(PRESS_SQUASH)
                .press_motion(CONTINUITY, CONTINUITY);
        }
        trigger = trigger.on_press(toggle);
    }
    shell = shell.child(trigger);

    // The action slot: the span stretches 0 ↔ 32 pt (beUI's `w-0`/`w-8`
    // width class through the continuity spring, restated as the
    // declarative width relayout) with its content clipped, and the keyed
    // action layer crossfades under the 4 px blur. Collapsed, the slot is
    // 0 wide with nothing mounted (beUI's aria-hidden + disabled read).
    let mut slot = el()
        .key(format!("{key}.action"))
        .h(CHIP_H)
        .items_center()
        .clip_x();
    if !reduce {
        slot = slot.animated_width(if expanded { CHIP_ACTION_W } else { 0.0 }, CONTINUITY);
    } else if expanded {
        slot = slot.w(CHIP_ACTION_W);
    }
    if expanded {
        let mut layer = el()
            .key(format!("{key}.action.open"))
            .absolute(0.0, 0.0)
            .size(CHIP_ACTION_W, CHIP_H)
            .center();
        layer = if reduce {
            layer.transition(Transition::none())
        } else {
            layer
                .transition(Transition::blur(LABEL_BLUR))
                .transition_motion(CONTINUITY, CONTINUITY)
        };
        // The action button (`w-8 h-10` rounded, the muted tone; its
        // `hover:text-foreground` is the port's one deferred lane — the
        // static tone carries the read).
        let mut action = el()
            .key(format!("{key}.action.btn"))
            .role("button")
            .label(cfg.action_label.clone())
            .size(CHIP_ACTION_W, CHIP_H)
            .radius(CHIP_H / 2.0)
            .center()
            .focusable(!disabled)
            .child(cfg.action_icon);
        if disabled {
            action = action.disabled(true).opacity(0.5);
        } else if !reduce {
            action = action
                .press_scale(PRESS_SQUASH)
                .press_motion(CONTINUITY, CONTINUITY)
                .on_press(run_action);
        } else {
            action = action.on_press(run_action);
        }
        slot = slot.child(layer.child(action));
    }
    shell.child(slot)
}

// ── the glyphs ──────────────────────────────────────────────────────────────

/// lucide `Bell` (beUI's expandable-button demo icon), rebuilt from a ring,
/// a lip and a clapper — no font glyphs. Drawn in a 16 × 16 box.
pub fn bell_icon(key: impl Into<String>, tone: rune::Color) -> El {
    let key = key.into();
    let stroke = 1.35;
    el().key(format!("{key}.bell"))
        .size(16.0, 16.0)
        // The dome: the upper half of a ring (lucide's 6-unit arc), clipped.
        .child(
            el().key(format!("{key}.dome"))
                .absolute(0.0, 0.0)
                .size(16.0, 5.5)
                .clip_y()
                .child(
                    el().key(format!("{key}.dome-ring"))
                        .absolute(4.0, 1.4)
                        .size(8.0, 8.0)
                        .radius(4.0)
                        .border(stroke, tone),
                ),
        )
        // The lip (lucide's flared base bar).
        .child(
            el().key(format!("{key}.lip"))
                .absolute(2.0, 10.7)
                .size(12.0, stroke)
                .radius(stroke / 2.0)
                .fill(tone),
        )
        // The clapper (lucide's small base arc).
        .child(
            el().key(format!("{key}.clapper"))
                .absolute(6.7, 13.3)
                .size(2.6, 1.4)
                .radius(0.7)
                .fill(tone),
        )
}

/// lucide `X` (beUI's expandable-chip demo icon), rebuilt from two crossed
/// bars — the alert's close-control idiom. Drawn in a 14 × 14 box.
pub fn cross_icon(key: impl Into<String>, tone: rune::Color) -> El {
    let key = key.into();
    let arm = |name: &str, rad: f32| {
        el().key(format!("{key}.{name}"))
            .absolute(2.8, 6.4)
            .size(8.4, 1.2)
            .radius(0.6)
            .fill(tone)
            .rotate(rad)
    };
    el().key(format!("{key}.cross"))
        .size(14.0, 14.0)
        .child(arm("arm-a", std::f32::consts::FRAC_PI_4))
        .child(arm("arm-b", -std::f32::consts::FRAC_PI_4))
}

/// The `Rc`-erased change callback (the toast board's `OnDismiss` shape).
fn shared_change<S: 'static>(f: impl Fn(&mut S, bool) + 'static) -> OnToggle<S> {
    Rc::new(f)
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;
    use crate::theme::theme;

    struct S {
        open: bool,
        changes: Vec<bool>,
        ran: usize,
        disabled: bool,
        reduce: bool,
        collapse: bool,
    }

    impl Default for S {
        fn default() -> S {
            S {
                open: false,
                changes: Vec::new(),
                ran: 0,
                disabled: false,
                reduce: false,
                collapse: true,
            }
        }
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(12.0)
            .fill(t.bg)
            .child(expandable_button(
                ExpandableButton::new(bell_icon("bell", t.text), "Notifications")
                    .key("expandable")
                    .expanded(s.open)
                    .disabled(s.disabled)
                    .reduce_motion(s.reduce),
                |s: &mut S, open| {
                    s.open = open;
                    s.changes.push(open);
                },
                &t,
            ))
            .child(expandable_chip(
                ExpandableChip::new("React", cross_icon("x", t.text_secondary), "Remove React")
                    .key("chip")
                    .expanded(s.open)
                    .collapse_on_action(s.collapse)
                    .disabled(s.disabled)
                    .reduce_motion(s.reduce),
                |s: &mut S, open| {
                    s.open = open;
                    s.changes.push(open);
                },
                |s: &mut S| s.ran += 1,
                &t,
            ))
    }

    fn env() -> Env {
        Env {
            system_dark: false,
            scale: 2.0,
        }
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        info(rt, key).rect
    }

    fn settle(rt: &mut Runtime<S>) {
        for _ in 0..180 {
            rt.frame(1.0 / 60.0);
            if !rt.animating {
                break;
            }
        }
    }

    fn centre(rt: &Runtime<S>, key: &str) -> (f32, f32) {
        let [x, y, w, h] = rect(rt, key);
        (x + w / 2.0, y + h / 2.0)
    }

    #[test]
    fn the_button_collapses_to_the_icon_and_grows_with_the_label() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), env());
        rt.frame(0.0);

        // Collapsed: the 44 pt pill carries the icon slot only, the label
        // unmounted, aria-expanded false.
        let shell = rect(&rt, "expandable");
        assert_eq!(shell[3], BTN_H, "the pill is 44 pt tall");
        assert!((shell[2] - BTN_H).abs() < 0.5, "icon-only width");
        assert!(rt.find("expandable.label").is_none(), "no label mounted");
        assert_eq!(
            info(&rt, "expandable").expanded,
            Some(false),
            "aria-expanded false"
        );
        assert_eq!(
            info(&rt, "expandable").label.as_deref(),
            Some("Notifications"),
            "the label names the button"
        );

        // A press expands: the change routes back, the label mounts, the
        // pill glides wide (settle lands the layout spring).
        let (x, y) = centre(&rt, "expandable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.changes, [true], "one change, the next state");
        assert!(rt.find("expandable.label").is_some(), "the label mounted");
        assert_eq!(
            info(&rt, "expandable").expanded,
            Some(true),
            "aria-expanded true"
        );
        settle(&mut rt);
        let grown = rect(&rt, "expandable");
        assert!(
            grown[2] > shell[2] + 40.0,
            "the pill grew for the label: {} → {}",
            shell[2],
            grown[2]
        );

        // The icon slot held its 36 pt box (layout="position").
        let slot = rect(&rt, "expandable.icon");
        assert_eq!(slot[2], BTN_ICON, "the icon slot stayed 36 pt wide");
    }

    #[test]
    fn the_chip_toggles_its_action_and_runs_it_with_the_refocus() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), env());
        rt.frame(0.0);

        // Collapsed: the action slot is 0 wide with nothing mounted.
        let chip = rect(&rt, "chip");
        let trigger = rect(&rt, "chip.trigger");
        assert!(
            (trigger[0] + trigger[2] - (chip[0] + chip[2])).abs() < 0.5,
            "the trigger fills the collapsed chip"
        );
        assert!(rt.find("chip.action.open").is_none(), "no action mounted");
        assert_eq!(
            info(&rt, "chip.trigger").expanded,
            Some(false),
            "aria-expanded false"
        );

        // A press on the trigger reveals the action: the slot stretches to
        // 32 pt and the button mounts.
        let (x, y) = centre(&rt, "chip.trigger");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.changes, [true], "the toggle routed back");
        assert!(rt.find("chip.action.open").is_some(), "the action mounted");
        settle(&mut rt);
        let slot = rect(&rt, "chip.action");
        assert!((slot[2] - CHIP_ACTION_W).abs() < 0.5, "the slot is 32 pt");

        // The action's press runs, collapses the chip and re-focuses the
        // trigger (beUI's collapseOnAction).
        let (x, y) = centre(&rt, "chip.action.btn");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.ran, 1, "the action ran");
        assert_eq!(rt.state.changes.last(), Some(&false), "the chip collapsed");
        assert_eq!(
            rt.presented_focus_key(),
            Some("chip.trigger"),
            "the focus returned to the trigger"
        );
        settle(&mut rt);
        assert!(
            rt.find("chip.action.open").is_none(),
            "the action unmounted"
        );

        // collapseOnAction off: the action runs and the chip stays open.
        rt.update(|s: &mut S, _| {
            s.collapse = false;
            s.open = true;
            s.changes.clear();
        });
        rt.frame(1.0 / 60.0);
        settle(&mut rt);
        let (x, y) = centre(&rt, "chip.action.btn");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.ran, 2, "the action ran again");
        assert_eq!(rt.state.changes.last(), None, "no collapse");
        assert!(
            rt.presented_focus_key() != Some("chip.trigger"),
            "the focus stayed with the action"
        );
    }

    #[test]
    fn a_chip_mounting_expanded_shows_its_action_at_once() {
        // beUI's `initial={false}`: a chip whose caller mounts it expanded
        // renders the action revealed — no enter flight on the first tree.
        let mut rt = Runtime::new(
            S {
                open: true,
                ..S::default()
            },
            view,
            (400.0, 300.0),
            env(),
        );
        rt.frame(0.0);
        let slot = rect(&rt, "chip.action");
        assert!((slot[2] - CHIP_ACTION_W).abs() < 0.5, "the slot is 32 pt");
        let btn = rect(&rt, "chip.action.btn");
        assert_eq!(btn[2], CHIP_ACTION_W, "the action button mounted");
        let glyph = info(&rt, "x.cross");
        assert!(glyph.opacity > 0.99, "the cross reads at once");
        assert_eq!(glyph.rect[2], 14.0, "the cross has its 14 pt box");
    }

    #[test]
    fn disabled_controls_freeze() {
        let mut rt = Runtime::new(
            S {
                disabled: true,
                ..S::default()
            },
            view,
            (400.0, 300.0),
            env(),
        );
        rt.frame(0.0);

        // Both controls wash to 50 % and take no press.
        assert!(
            (info(&rt, "expandable").opacity - 0.5).abs() < 0.01,
            "washed"
        );
        assert!(
            rt.try_focus_by_role("button", "Notifications").is_err(),
            "the disabled pill refuses focus"
        );
        let (x, y) = centre(&rt, "expandable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let (x, y) = centre(&rt, "chip.trigger");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.changes.is_empty(), "nothing answered");
    }

    #[test]
    fn reduce_motion_swaps_without_the_flight() {
        let mut rt = Runtime::new(
            S {
                reduce: true,
                ..S::default()
            },
            view,
            (400.0, 300.0),
            env(),
        );
        rt.frame(0.0);
        let shell = rect(&rt, "expandable");

        // The label mounts already landed (beUI's `duration: 0`) and the
        // pill's footprint snaps wide — the text's own measure lands the
        // next frame, nothing animates.
        let (x, y) = centre(&rt, "expandable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert!(rt.find("expandable.label").is_some(), "the label mounted");
        let grown = rect(&rt, "expandable");
        assert!(
            grown[2] > shell[2] + 40.0,
            "the footprint snapped at once: {} → {}",
            shell[2],
            grown[2]
        );
        assert!(!rt.animating, "nothing animates");
    }
}
