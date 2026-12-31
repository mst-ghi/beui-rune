//! The beUI `Animated Collapsible`, ported from React + Motion to a Rune
//! element builder.
//!
//! beUI measures its body with a `ResizeObserver`, drives the wrapper's height
//! between `0` and the measured size on the `SPRING_LAYOUT` spring, and hides
//! the overflow while it moves; the indicator chevron turns 180° on the same
//! spring, and the body itself fades (0.18 s in, 0.12 s out). Rune folds most
//! of that into one primitive: [`El::animated_height_auto`] animates the panel
//! between `0` and its intrinsic content height on the given spring, clips the
//! overflow itself while collapsed or in flight, and hands the panel back its
//! natural height once settled, so later content growth still reflows. Framer
//! closed on a 1 px box to keep its transform projection continuous at zero —
//! Rune's analytic relayout lands exactly at `0`, so the port closes flush;
//! and the body fade maps onto the clip, because Rune moves real layout
//! instead of projecting a transform, leaving no projection artifact for a
//! fade to hide. Upstream keeps the closed body mounted but `inert`; the port
//! keeps it mounted, clipped to nothing, and out of the accessibility tree
//! ([`El::a11y_hidden`]) until it opens.

use std::rc::Rc;

use rune::tok::type_;
use rune::{Color, El, Spring, TextStyle, col, el, row, text};

use crate::motion::SPRING_LAYOUT;
use crate::theme::BeuiTheme;

/// Trigger row height floor (`min-h-10`).
const TRIGGER_MIN_H: f32 = 40.0;
/// Trigger inline padding (`px-3`).
const TRIGGER_PX: f32 = 12.0;
/// Trigger vertical padding (`py-2`).
const TRIGGER_PY: f32 = 8.0;
/// Gap between the title and the indicator (`gap-3`).
const TRIGGER_GAP: f32 = 12.0;
/// Trigger radius (`rounded-2xl`).
const TRIGGER_RADIUS: f32 = 16.0;
/// Title (`text-sm font-medium leading-5`).
const TITLE: TextStyle = TextStyle {
    size: 14.0,
    weight: 500.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};
/// Indicator slot (`size-4`).
const INDICATOR: f32 = 16.0;
/// The chevron glyph inside the slot (a `size-4` lucide chevron is 10 pt of ink).
const GLYPH_W: f32 = 10.0;
const GLYPH_H: f32 = 5.6;
const ARM_W: f32 = 6.4;
const ARM_H: f32 = 1.6;
const ARM_RADIUS: f32 = 0.8;

/// Knobs for [`collapsible`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct Collapsible {
    title: String,
    content: El,
    open: bool,
    disabled: bool,
    spring: Spring,
}

impl Collapsible {
    /// A collapsible section with the given trigger title and body. The body
    /// stays mounted while closed, so its own state (a field, a count) is not
    /// reset by hiding it.
    pub fn new(title: impl Into<String>, content: El) -> Collapsible {
        Collapsible {
            title: title.into(),
            content,
            open: false,
            disabled: false,
            spring: SPRING_LAYOUT,
        }
    }

    /// Whether the content is shown (beUI's controlled `open`).
    pub fn open(mut self, open: bool) -> Collapsible {
        self.open = open;
        self
    }

    /// Ignore toggles so the content stays as it is (beUI's `disabled`).
    pub fn disabled(mut self, disabled: bool) -> Collapsible {
        self.disabled = disabled;
        self
    }

    /// Overrides the panel and chevron spring (beUI's `SPRING_LAYOUT`).
    pub fn spring(mut self, spring: Spring) -> Collapsible {
        self.spring = spring;
        self
    }
}

/// Renders a beUI animated collapsible. `on_open_change` receives the next
/// state when the trigger is pressed (beUI's `onOpenChange`) — the caller owns
/// the `open` state and hands it back through
/// [`Collapsible::open`], exactly like the React controlled prop.
///
/// ```rust,ignore
/// collapsible(
///     Collapsible::new("Additional information", details_body()),
///     s.details_open,
///     |s: &mut App, open: bool| s.details_open = open,
///     &t,
/// )
/// ```
pub fn collapsible<S: 'static>(
    cfg: Collapsible,
    on_open_change: impl Fn(&mut S, bool) + 'static,
    t: &BeuiTheme,
) -> El {
    let Collapsible {
        title,
        content,
        open,
        disabled,
        spring,
    } = cfg;
    let on_open_change = Rc::new(on_open_change);

    let mut trigger = row()
        .key("collapsible-trigger")
        .min_h(TRIGGER_MIN_H)
        .w_full()
        .px(TRIGGER_PX)
        .py(TRIGGER_PY)
        .gap(TRIGGER_GAP)
        .radius(TRIGGER_RADIUS)
        .center_y()
        .role("button")
        .label(title.clone())
        .controls("collapsible-content")
        .expanded(open)
        .hover_fill(t.hover)
        .child(
            text(title.clone())
                .key("collapsible-title")
                .font(TITLE)
                .color(t.text),
        )
        .child(
            el().key("collapsible-indicator")
                .a11y_hidden()
                .size(INDICATOR, INDICATOR)
                .center()
                .rotate(if open { std::f32::consts::PI } else { 0.0 })
                .rotate_motion(spring)
                .child(chevron_down("collapsible-chevron", t.text_secondary)),
        );
    if disabled {
        trigger = trigger.disabled(true);
    } else {
        trigger = trigger.on_press({
            let on_open_change = Rc::clone(&on_open_change);
            let next = !open;
            move |s: &mut S| on_open_change(s, next)
        });
    }

    let mut panel = col()
        .key("collapsible-content")
        .w_full()
        .role("region")
        .label(title)
        .animated_height_auto(open, spring)
        .child(content);
    if !open {
        panel = panel.a11y_hidden();
    }

    col()
        .key("collapsible")
        .w_full()
        .child(trigger)
        .child(panel)
}

/// beUI's chevron indicator (`ChevronDown` at `text-muted-foreground`),
/// rebuilt from two rotated bars so it never depends on font glyphs. The
/// wrapper above turns the whole glyph 180° when the section opens. Shared
/// with the accordion's rows.
pub(crate) fn chevron_down(key: impl Into<String>, color: Color) -> El {
    let key = key.into();
    // A 10 × 5.6 box; each arm pivots about its own centre by ±45°.
    let arm = |key: String, x: f32, rad: f32| {
        el().key(key)
            .absolute(x, (GLYPH_H - ARM_H) / 2.0)
            .size(ARM_W, ARM_H)
            .radius(ARM_RADIUS)
            .fill(color)
            .rotate(rad)
    };
    el().key(key.clone())
        .size(GLYPH_W, GLYPH_H)
        .child(arm(format!("{key}-l"), 0.0, std::f32::consts::FRAC_PI_4))
        .child(arm(
            format!("{key}-r"),
            GLYPH_W - ARM_W,
            -std::f32::consts::FRAC_PI_4,
        ))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col, el};

    use super::*;
    use crate::theme::theme;

    #[derive(Default)]
    struct S {
        open: bool,
        changed: u32,
    }

    /// The anatomy view: the example collapsible above a fixed slab, so the
    /// test can watch the seam move under the panel.
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col().w_full().h_full().fill(t.bg).pt(20.0).child(
            col()
                .w(360.0)
                .child(collapsible(
                    Collapsible::new("Additional information", body(t.text_secondary)).open(s.open),
                    |s: &mut S, open: bool| {
                        s.open = open;
                        s.changed += 1;
                    },
                    &t,
                ))
                .child(
                    el().key("below")
                        .w_full()
                        .h(24.0)
                        .radius(6.0)
                        .fill(t.control_track),
                ),
        )
    }

    /// The same section with toggles ignored.
    fn view_disabled(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col()
            .w_full()
            .h_full()
            .fill(t.bg)
            .pt(20.0)
            .child(collapsible(
                Collapsible::new("Additional information", body(t.text_secondary))
                    .disabled(true)
                    .open(s.open),
                |s: &mut S, _| s.open = !s.open,
                &t,
            ))
    }

    /// The example body: the muted paragraph plus the close control, with a
    /// fixed 64 pt slab standing in for the text so heights are deterministic.
    fn body(muted: Color) -> El {
        col()
            .key("collapsible-body")
            .w_full()
            .pt(12.0)
            .gap(12.0)
            .child(
                el().key("body-slab")
                    .w_full()
                    .h(64.0)
                    .radius(8.0)
                    .fill(muted),
            )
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

    /// The panel's intrinsic open height: the 12 pt lead plus the 64 pt slab.
    const OPEN_H: f32 = 76.0;

    #[test]
    fn the_trigger_rows_the_title_indicator_and_a_clipped_closed_panel() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 300.0), env);
        rt.frame(0.0);

        let trigger = listed(&rt, "collapsible-trigger").expect("the trigger mounts");
        assert_eq!(trigger.role, "button");
        assert_eq!(trigger.label.as_deref(), Some("Additional information"));
        assert_eq!(
            trigger.expanded,
            Some(false),
            "the trigger says it can open and is closed"
        );
        assert!(
            (trigger.rect[3] - 40.0).abs() < 0.5,
            "min-h-10: {:?}",
            trigger.rect
        );

        let indicator = listed(&rt, "collapsible-indicator").expect("the indicator mounts");
        assert!((indicator.rect[2] - INDICATOR).abs() < 0.5, "size-4");
        assert!(
            (indicator.rect[2] - INDICATOR).abs() < 0.5
                && rect(&rt, "collapsible-chevron-l")[0] < rect(&rt, "collapsible-chevron-r")[0],
            "the chevron bars sit in the trailing slot"
        );

        let panel = listed(&rt, "collapsible-content").expect("the panel stays mounted");
        assert_eq!(panel.role, "region", "beUI's content is a named region");
        assert_eq!(panel.label.as_deref(), Some("Additional information"));
        assert!(
            panel.rect[3] < 0.5,
            "closed panel has no height: {:?}",
            panel.rect
        );
        assert!(
            listed(&rt, "body-slab").unwrap().visible[3] < 0.5,
            "the closed panel hides its body: {:?}",
            listed(&rt, "body-slab").unwrap().visible
        );
        assert!(
            (rect(&rt, "below")[1] - (trigger.rect[1] + trigger.rect[3])).abs() < 0.5,
            "the slab sits right under the trigger while closed"
        );
        assert!(
            rt.find_all_by_role("region", "Additional information")
                .is_empty(),
            "the closed region stays out of the accessibility tree"
        );
    }

    #[test]
    fn pressing_the_trigger_opens_the_panel_and_the_content_below_follows() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 300.0), env);
        rt.frame(0.0);
        let slab_before = rect(&rt, "below")[1];

        let (x, y) = rt
            .find("collapsible-trigger")
            .expect("the trigger is pressable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);

        let mid = rect(&rt, "collapsible-content")[3];
        assert!(
            mid > 1.0 && mid < OPEN_H,
            "expected a mid-open height in (0, {OPEN_H}), got {mid}"
        );
        assert!(
            listed(&rt, "body-slab").unwrap().visible[3] < OPEN_H - 12.0,
            "the panel clips its body while it grows: {:?}",
            listed(&rt, "body-slab").unwrap().visible
        );
        let slab_mid = rect(&rt, "below")[1];
        assert!(
            slab_mid > slab_before + 1.0 && slab_mid < slab_before + OPEN_H,
            "the slab is already gliding down: {slab_before} → {slab_mid}"
        );

        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        let panel = listed(&rt, "collapsible-content").expect("the panel is still mounted");
        assert!(
            (panel.rect[3] - OPEN_H).abs() < 0.5,
            "the panel settles at its content height: {:?}",
            panel.rect
        );
        assert!(
            (listed(&rt, "body-slab").unwrap().visible[3] - 64.0).abs() < 0.5,
            "the settled panel shows the whole body"
        );
        assert_eq!(
            panel.expanded, None,
            "expanded lives on the trigger, not the region"
        );
        assert_eq!(
            listed(&rt, "collapsible-trigger").unwrap().expanded,
            Some(true)
        );
        let slab_after = rect(&rt, "below")[1];
        assert!(
            (slab_after - slab_before - OPEN_H).abs() < 0.5,
            "the slab lands exactly one panel lower: {slab_before} → {slab_after}"
        );
        let tree = rt.accessibility_json().to_string();
        assert!(
            !rt.find_all_by_role("region", "Additional information")
                .is_empty(),
            "the open region is exposed: {tree}"
        );
    }

    #[test]
    fn closing_folds_the_panel_back_and_a_mid_flight_press_reverses_it() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                open: true,
                ..S::default()
            },
            view,
            (420.0, 300.0),
            env,
        );
        rt.frame(0.0);
        // Opening lands immediately on mount, so the panel is at rest already.
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert!((rect(&rt, "collapsible-content")[3] - OPEN_H).abs() < 0.5);

        let (x, y) = rt.find("collapsible-trigger").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let mid = rect(&rt, "collapsible-content")[3];
        assert!(mid > 1.0 && mid < OPEN_H, "the panel is mid-fold: {mid}");

        // Reversal: pressing again mid-fold re-opens from the current height
        // and velocity — the fold keeps easing down for a moment before the
        // spring turns it around, but it never snaps to either end.
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        let reversed = rect(&rt, "collapsible-content")[3];
        assert!(
            reversed > 1.0 && reversed < OPEN_H,
            "the reversal stays mid-flight: {mid} → {reversed}"
        );
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            (rect(&rt, "collapsible-content")[3] - OPEN_H).abs() < 0.5,
            "the panel is open again"
        );

        // A clean close folds flush to zero.
        let (x, y) = rt.find("collapsible-trigger").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        let panel = listed(&rt, "collapsible-content").expect("the panel stays mounted");
        assert!(panel.rect[3] < 0.5, "closed flush: {:?}", panel.rect);
        assert_eq!(panel.expanded, None);
        assert_eq!(
            listed(&rt, "collapsible-trigger").unwrap().expanded,
            Some(false)
        );
    }

    #[test]
    fn a_disabled_collapsible_ignores_the_trigger() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_disabled, (420.0, 300.0), env);
        rt.frame(0.0);

        let trigger = listed(&rt, "collapsible-trigger").unwrap();
        assert!(trigger.disabled, "the trigger reports disabled");

        let trigger_box = rect(&rt, "collapsible-trigger");
        let (x, y) = (
            trigger_box[0] + trigger_box[2] / 2.0,
            trigger_box[1] + trigger_box[3] / 2.0,
        );
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(
            rect(&rt, "collapsible-content")[3] < 0.5,
            "the press never opened the panel"
        );
    }
}
