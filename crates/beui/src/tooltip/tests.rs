//! The thirteen headless tooltip tests, in their own file so the module and
//! its suite push separately (the previous single-file payload kept landing
//! truncated at the arrow layer).

use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime, col, row};

use super::*;
use crate::button::{Button, ButtonVariant, button};
use crate::theme::theme;

struct S {
    tips: TooltipShared,
    /// beUI's `onOpenChange` recordings, tagged per tooltip.
    changes: Vec<(&'static str, bool)>,
    arrow: bool,
    disabled: bool,
    reduce: bool,
    as_label: bool,
    /// beUI's controlled `open`, pinned from the tests.
    pinned: Option<bool>,
    /// The toolbar's top padding — 12 for the flip test, 120 otherwise.
    top_pad: f32,
}

impl Default for S {
    fn default() -> S {
        S {
            tips: TooltipShared::new(),
            changes: Vec::new(),
            arrow: false,
            disabled: false,
            reduce: false,
            as_label: false,
            pinned: None,
            top_pad: 120.0,
        }
    }
}

fn label_text(s: &str, t: &BeuiTheme) -> El {
    text(s.to_string()).font(TOOLTIP_TEXT).color(t.text)
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let t = theme(false);
    let a = button(
        "Alpha",
        Button::new().variant(ButtonVariant::Secondary),
        |_: &mut S| {},
        &t,
    );
    let b = button(
        "Beta",
        Button::new().variant(ButtonVariant::Secondary),
        |_: &mut S| {},
        &t,
    );
    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .pt(s.top_pad)
        .items_center()
        .child(
            row()
                .gap(48.0)
                .child(tooltip(
                    Tooltip::new(a, label_text("More context", &t))
                        .key("tip-a")
                        .side(Side::Top)
                        .arrow(s.arrow)
                        .disabled(s.disabled)
                        .reduce_motion(s.reduce)
                        .as_label(s.as_label)
                        .label_text("Copy")
                        .open(s.pinned),
                    &s.tips,
                    |s: &mut S, open| s.changes.push(("a", open)),
                    &t,
                ))
                .child(tooltip(
                    Tooltip::new(b, label_text("Other context", &t)).key("tip-b"),
                    &s.tips,
                    |s: &mut S, open| s.changes.push(("b", open)),
                    &t,
                )),
        )
}

fn env() -> Env {
    Env {
        system_dark: false,
        scale: 2.0,
    }
}

fn listed(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    listed(rt, key)
        .unwrap_or_else(|| panic!("{key} is not mounted"))
        .rect
}

fn settle(rt: &mut Runtime<S>) {
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
        if !rt.animating {
            break;
        }
    }
}

/// The 120 ms hover delay in frames, plus slack.
const DELAY_FRAMES: usize = 12;
/// The corridor's 140 ms leave delay in frames, plus slack.
const GRACE_FRAMES: usize = 11;

fn hover(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = rt.find(key).expect("the trigger is hoverable");
    rt.pointer_move(x, y);
}

fn open_and_settle(rt: &mut Runtime<S>, key: &str) -> [f32; 4] {
    hover(rt, key);
    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    let surface = format!("{key}.surface");
    assert!(
        listed(rt, &surface).is_some(),
        "the label opened after the delay"
    );
    settle(rt);
    rect(rt, &surface)
}

#[test]
fn the_label_stays_shut_until_asked_and_the_pinned_open_shows_without_hover() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);

    // Anatomy: two triggers keyed for their anchors, nothing mounted.
    let trigger = listed(&rt, "tip-a").expect("the trigger mounts");
    assert_eq!(trigger.role, "button");
    assert_eq!(trigger.label.as_deref(), Some("Alpha"));
    assert!(listed(&rt, "tip-a.surface").is_none(), "closed: no label");
    assert!(
        rt.find_all_by_role("tooltip", "More context").is_empty(),
        "closed: nothing in the accessibility tree"
    );
    assert_eq!(
        rt.state.changes,
        Vec::<(&str, bool)>::new(),
        "a pointer resting elsewhere is not news"
    );

    // beUI's controlled `open`: pinned shown without any hover.
    let s = S {
        pinned: Some(true),
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());

    rt.frame(0.0);
    assert!(
        listed(&rt, "tip-a.surface").is_some(),
        "the pinned label shows"
    );

    // `Some(false)` never shows — beUI's "an inert anchor keeps it
    // hidden". The hover still runs and reports (beUI's controlled
    // `onOpenChange`), but the display follows the pin.
    let s = S {
        pinned: Some(false),
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());
    rt.frame(0.0);
    hover(&mut rt, "tip-a");
    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "the pinned-closed label never shows"
    );
    assert_eq!(
        rt.state.changes,
        vec![("a", true)],
        "the hover still reported to the controlled caller"
    );
}

#[test]
fn hover_opens_above_the_anchor_after_the_delay() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);

    hover(&mut rt, "tip-a");
    // Mid-delay: nothing yet (a pass shorter than the delay says nothing).
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "the wait holds the label shut"
    );

    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    let surface = listed(&rt, "tip-a.surface").expect("the label opened");
    assert_eq!(surface.role, "tooltip", "beUI's surface role");
    assert_eq!(
        rt.find_all_by_role("tooltip", "More context").len(),
        1,
        "the open label is in the accessibility tree"
    );
    assert_eq!(
        rt.state.changes,
        vec![("a", true)],
        "one real change reaches the consumer"
    );

    // The 8-point gap (beUI's `offset(sideOffset ?? 8)`).
    let trigger = rect(&rt, "tip-a");
    let gap = trigger[1] - (surface.rect[1] + surface.rect[3]);
    assert!(
        (gap - DEFAULT_SIDE_OFFSET).abs() < 0.5,
        "the surface rides 8 pt above the anchor: {gap}"
    );

    settle(&mut rt);
    let settled = listed(&rt, "tip-a.surface").expect("the label stays");
    assert!(
        (settled.opacity - 1.0).abs() < 0.01,
        "the label rests whole: {}",
        settled.opacity
    );
}

#[test]
fn a_pass_shorter_than_the_delay_never_opens_and_leaving_fades_the_label_out() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);

    // The quick pass: in and out inside the wait.
    hover(&mut rt, "tip-a");
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_move(10.0, 290.0);
    for _ in 0..DELAY_FRAMES + GRACE_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "the drive-by never opened the label"
    );

    // The open-then-leave: the exit fades before the label unmounts.
    let surface_rect = open_and_settle(&mut rt, "tip-a");
    let (x, y) = (
        surface_rect[0] + surface_rect[2] / 2.0,
        surface_rect[1] + surface_rect[3] / 2.0,
    );
    hover(&mut rt, "tip-a");
    for _ in 0..2 {
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_move(x, y + 120.0);
    for _ in 0..GRACE_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    let leaving = listed(&rt, "tip-a.surface").expect("the label is on its way out");
    assert!(
        leaving.exiting && leaving.opacity < 1.0,
        "the exit plays: exiting={} opacity={}",
        leaving.exiting,
        leaving.opacity
    );
    assert_eq!(
        rt.state.changes.last(),
        Some(&("a", false)),
        "the close reached the consumer"
    );
    settle(&mut rt);
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "the label unmounts after its exit"
    );
}

#[test]
fn the_pointer_crossing_onto_the_surface_holds_it_open() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);
    let surface_rect = open_and_settle(&mut rt, "tip-a");

    // From the trigger onto the surface, through the 8-point gap: the
    // surface's own hover holds the label (beUI's hoverable content).
    let (cx, cy) = (
        surface_rect[0] + surface_rect[2] / 2.0,
        surface_rect[1] + surface_rect[3] / 2.0,
    );
    rt.pointer_move(cx, cy);
    for _ in 0..GRACE_FRAMES + DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_some(),
        "the surface's own hover holds the label"
    );
    assert!(
        !rt.state.changes.iter().any(|&(_, open)| !open),
        "no close was ever reported"
    );

    // And back onto the trigger: still held (the corridor back).
    let (x, y) = rt.find("tip-a").unwrap();
    rt.pointer_move(x, y);
    for _ in 0..GRACE_FRAMES + DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_some(),
        "the way back holds the label too"
    );

    // Off both, the label goes.
    rt.pointer_move(10.0, 290.0);
    for _ in 0..GRACE_FRAMES + 4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        !rt.state.tips.is_open("tip-a"),
        "leaving both boxes closes the label"
    );
}

#[test]
fn a_warm_toolbar_hands_off_instantly_one_label_at_a_time() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);
    open_and_settle(&mut rt, "tip-a");
    assert!(rt.state.tips.is_open("tip-a"));

    // The pointer crosses to Beta: Beta opens the moment its own wait
    // ends — no second delay, no fade — and Alpha's label goes at once.
    hover(&mut rt, "tip-b");
    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    let b = listed(&rt, "tip-b.surface").expect("the neighbour opened");
    assert!(
        (b.opacity - 1.0).abs() < 0.01 && (b.scale - 1.0).abs() < 0.001,
        "the warm label landed without a flight: opacity={} scale={}",
        b.opacity,
        b.scale
    );
    assert!(
        !rt.state.tips.is_open("tip-a"),
        "the hand-off retired the first label"
    );
    assert_eq!(
        rt.state.changes,
        vec![("a", true), ("b", true)],
        "both labels reported their turn (the replaced one's observer is              not run by the hand-off)"
    );
    settle(&mut rt);
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "the replaced label is gone"
    );
    assert!(listed(&rt, "tip-b.surface").is_some());
}

#[test]
fn a_fresh_close_keeps_the_window_warm_for_the_next_hover() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);
    open_and_settle(&mut rt, "tip-a");
    // Leave, and re-enter inside the 300 ms skip window.
    rt.pointer_move(10.0, 290.0);
    for _ in 0..GRACE_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.tips.is_open("tip-a"), "the label closed");
    hover(&mut rt, "tip-a");
    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    let again = listed(&rt, "tip-a.surface").expect("the label reopened");
    assert!(
        (again.opacity - 1.0).abs() < 0.01,
        "the warm window skipped the fade: {}",
        again.opacity
    );
}

#[test]
fn keyboard_focus_reveals_instantly_escape_dismisses_and_focus_out_closes() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);

    // Tab focus: the label lands at once, without a flight.
    rt.try_focus_by_role("button", "Alpha")
        .expect("the trigger takes focus");
    rt.frame(1.0 / 60.0);
    let surface = listed(&rt, "tip-a.surface").expect("the focus reveal");
    assert!(
        (surface.opacity - 1.0).abs() < 0.01 && (surface.scale - 1.0).abs() < 0.001,
        "no entrance played: opacity={} scale={}",
        surface.opacity,
        surface.scale
    );
    assert_eq!(rt.state.changes, vec![("a", true)]);

    // Escape is a key press: the label goes at once.
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::NONE,
    });
    rt.frame(1.0 / 60.0);
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "the escape dismissal does not wait or fade"
    );
    assert_eq!(
        rt.state.changes,
        vec![("a", true), ("a", false)],
        "the close reached the consumer"
    );

    // Focus out closes the way keyboard opened it: away to Beta (a no-op
    // close — the label is already shut), back to Alpha (opens at once),
    // then away again (closes without a flight).
    rt.try_focus_by_role("button", "Beta").unwrap();
    rt.frame(1.0 / 60.0);
    assert!(listed(&rt, "tip-a.surface").is_none());
    rt.try_focus_by_role("button", "Alpha").unwrap();
    rt.frame(1.0 / 60.0);
    let surface = listed(&rt, "tip-a.surface").expect("the focus reveal again");
    assert!(
        (surface.opacity - 1.0).abs() < 0.01,
        "no entrance played: {}",
        surface.opacity
    );
    rt.try_focus_by_role("button", "Beta").unwrap();
    rt.frame(1.0 / 60.0);
    let leaving = listed(&rt, "tip-a.surface");
    assert!(
        leaving.is_none_or(|s| s.exiting),
        "the focus-out started the exit"
    );
    assert!(!rt.state.tips.is_open("tip-a"), "the store closed it");
}

#[test]
fn a_disabled_tooltip_never_shows() {
    let s = S {
        disabled: true,
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());
    rt.frame(0.0);

    hover(&mut rt, "tip-a");
    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "hover stays refused"
    );
    rt.try_focus_by_role("button", "Alpha").unwrap();
    rt.frame(1.0 / 60.0);
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "focus stays refused"
    );
    assert!(rt.state.changes.is_empty(), "nothing was ever reported");
}

#[test]
fn a_press_dismisses_and_holds_the_label_away_until_the_pointer_leaves() {
    let mut rt = Runtime::new(S::default(), view, (480.0, 300.0), env());
    rt.frame(0.0);
    let surface_rect = open_and_settle(&mut rt, "tip-a");

    // The press: beUI's onDown — gone at once.
    let (x, y) = rt.find("tip-a").unwrap();
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.tips.is_open("tip-a"), "the press dismissed it");
    assert!(
        listed(&rt, "tip-a.surface").is_none_or(|s| s.exiting),
        "the label left instantly"
    );
    rt.pointer_up(x, y);
    for _ in 0..DELAY_FRAMES + GRACE_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_none(),
        "hovering the pressed control does not bring it back"
    );

    // The pointer leaves, then returns: the label is reachable again.
    rt.pointer_move(10.0, 290.0);
    for _ in 0..GRACE_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    hover(&mut rt, "tip-a");
    for _ in 0..DELAY_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        listed(&rt, "tip-a.surface").is_some(),
        "a fresh hover opens the label again"
    );
    let _ = surface_rect;
}

#[test]
fn the_arrow_pokes_out_of_the_surface_edge_pointing_at_the_anchor() {
    let s = S {
        arrow: true,
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());
    rt.frame(0.0);
    let surface = open_and_settle(&mut rt, "tip-a");

    let arrow = rect(&rt, "tip-a.arrow");
    // The box spans 6 pt inside and 6 outside; the tip reaches 5 past the
    // outer edge (beUI's `tip.depth = border - ARROW_REACH`).
    let poke = arrow[1] + arrow[3] - (surface[1] + surface[3]);
    assert!(
        (poke - (ARROW_REACH - 1.0)).abs() < 0.5,
        "the tip rides 5 pt past the surface's bottom edge: {poke}"
    );
    let arrow_cx = arrow[0] + arrow[2] / 2.0;
    let surface_cx = surface[0] + surface[2] / 2.0;
    assert!(
        (arrow_cx - surface_cx).abs() < 0.5,
        "the arrow centres on the surface edge: {arrow_cx} vs {surface_cx}"
    );
}

#[test]
fn no_room_above_flips_the_label_below() {
    let s = S {
        top_pad: 12.0,
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());
    rt.frame(0.0);

    let surface = open_and_settle(&mut rt, "tip-a");
    let trigger = rect(&rt, "tip-a");
    let gap = surface[1] - (trigger[1] + trigger[3]);
    assert!(
        (gap - DEFAULT_SIDE_OFFSET).abs() < 0.5,
        "the label flipped under the anchor: {gap}"
    );
}

#[test]
fn reduced_motion_fades_the_label_without_the_shrink() {
    let s = S {
        reduce: true,
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());
    rt.frame(0.0);
    let surface_rect = open_and_settle(&mut rt, "tip-a");
    let (x, y) = (
        surface_rect[0] + surface_rect[2] / 2.0,
        surface_rect[1] + surface_rect[3] / 2.0,
    );
    hover(&mut rt, "tip-a");
    for _ in 0..2 {
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_move(x, y + 120.0);
    for _ in 0..GRACE_FRAMES {
        rt.frame(1.0 / 60.0);
    }
    let leaving = listed(&rt, "tip-a.surface").expect("the label is leaving");
    assert!(
        leaving.exiting && leaving.opacity < 1.0,
        "the fade still plays: exiting={} opacity={}",
        leaving.exiting,
        leaving.opacity
    );
    assert!(
        (leaving.scale - 1.0).abs() < 0.001,
        "the shrink stays put: {}",
        leaving.scale
    );
    settle(&mut rt);
}

#[test]
fn as_label_mounts_the_hidden_name_and_keeps_the_surface_out_of_the_tree() {
    let s = S {
        as_label: true,
        ..S::default()
    };
    let mut rt = Runtime::new(s, view, (480.0, 300.0), env());
    rt.frame(0.0);

    // The hidden label span exists while the label is closed, so the name
    // outlives the surface (beUI's hidden label element).
    assert!(
        listed(&rt, "tip-a.label").is_some(),
        "the hidden label mounts while closed"
    );
    assert!(
        rt.find_all_by_role("tooltip", "More context").is_empty(),
        "the label mode hides the surface from the tree"
    );
    // The trigger's own label wins Rune's name computation; the
    // `labelled_by` reference rides with it for icon-only triggers, whose
    // only label is the tooltip (beUI's asLabel use).
    let trigger = listed(&rt, "tip-a").expect("the trigger mounts");
    assert_eq!(trigger.accessible_name.as_deref(), Some("Alpha"));

    // Open: the surface shows but stays out of the tree.
    let _ = open_and_settle(&mut rt, "tip-a");
    assert!(
        rt.find_all_by_role("tooltip", "More context").is_empty(),
        "beUI's aria-hidden in label mode"
    );
    assert!(listed(&rt, "tip-a.label").is_some());
}
