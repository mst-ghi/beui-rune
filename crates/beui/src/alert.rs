//! The beUI `Alert`, ported from React + Motion to a Rune element builder.
//!
//! beUI's alert wraps its animated surface in `AnimatePresence` + `PresenceGate`:
//! the surface eases in from 6 pt above while fading, and folds back up and away
//! when dismissed, while siblings reflow on a layout spring. Rune's presence
//! system makes the wrapper unnecessary — the returned element carries its own
//! insertion and removal transitions, so the caller simply attaches it while the
//! alert should show and drops it from the tree when it should not (the same
//! pattern as upstream's `todo` example). The runtime plays the enter on mount
//! and keeps the element around to play the exit on removal; with
//! [`Transition::hold_layout`] the stack's seam closes analytically, so content
//! below glides up while the surface fades instead of popping.
//!
//! The four status icons are rebuilt from bars and rings — no font glyphs — and
//! a variant change crossfades the icon: the new one rises in from 4 pt below at
//! 0.9 scale while the old one lifts out 4 pt upward, beUI's `popLayout` swap.

use rune::tok::type_;
use rune::{Color, Curve, Easing, El, TextStyle, Transition, col, el, row, text};

use crate::theme::BeuiTheme;

/// Tone of the alert — its color pair, icon and semantics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertVariant {
    /// Neutral card surface.
    #[default]
    Default,
    /// Accent tint — information.
    Info,
    /// Emerald tint — success.
    Success,
    /// Amber tint — warning.
    Warning,
    /// Danger tint — something went wrong.
    Destructive,
}

impl AlertVariant {
    /// beUI's role: warnings and errors interrupt ("alert"), the rest inform
    /// ("status").
    fn role(self) -> &'static str {
        match self {
            Self::Warning | Self::Destructive => "alert",
            _ => "status",
        }
    }
}

/// Corner radius (`rounded-2xl`).
const RADIUS: f32 = 16.0;
/// Surface padding (`p-4`).
const PAD: f32 = 16.0;
/// Gap between icon, content and close control (`gap-3`).
const ROW_GAP: f32 = 12.0;
/// Gap between title, description and action (`space-y-1`).
const STACK_GAP: f32 = 4.0;
/// Extra top spacing before the action row (`pt-2` on top of the stack gap).
const ACTION_LEAD: f32 = 4.0;
/// Icon slot (`size-4`, nudged down `mt-0.5`).
const ICON: f32 = 16.0;
/// Close control (`size-8 rounded-full`).
const CLOSE: f32 = 28.0;
/// Stroke weight of the icon bars and rings (lucide's 2 px at 24 pt, scaled).
const STROKE: f32 = 1.6;

/// Title (`text-sm font-medium leading-5`).
const TITLE: TextStyle = TextStyle {
    size: 14.0,
    weight: 500.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};
/// Description (`text-sm leading-relaxed`, muted).
const DESCRIPTION: TextStyle = TextStyle {
    size: 14.0,
    weight: 400.0,
    line_height: 22.0,
    tracking: 0.0,
    ..type_::BODY
};

/// beUI's enter curve (transform `0.2s ease-out`; opacity rides the same lane).
const ENTER: Curve = Curve::Tween {
    duration: 0.2,
    easing: Easing::EASE_OUT,
};
/// beUI's exit curve (`0.12s ease-out`).
const EXIT: Curve = Curve::Tween {
    duration: 0.12,
    easing: Easing::EASE_OUT,
};
/// Icon crossfade enter (`0.18s ease-out`).
const ICON_ENTER: Curve = Curve::Tween {
    duration: 0.18,
    easing: Easing::EASE_OUT,
};
/// Icon crossfade exit (`0.1s ease-out`).
const ICON_EXIT: Curve = Curve::Tween {
    duration: 0.1,
    easing: Easing::EASE_OUT,
};
/// How far the surface travels as it comes and goes (Framer `translateY(-6px)`).
const TRAVEL: f32 = 6.0;
/// How far the icon travels during a variant swap (Framer `translateY(±4px)`).
const ICON_TRAVEL: f32 = 4.0;
/// How small the outgoing icon shrinks (Framer `scale(0.9)`).
const ICON_SCALE: f32 = 0.9;

/// Knobs for [`alert`]. Build it, tweak it, hand it in. (`El` carries no
/// `Debug`, so neither does this — the action slot holds one.)
#[derive(Clone)]
pub struct Alert {
    variant: AlertVariant,
    title: String,
    description: Option<String>,
    action: Option<El>,
    close_button: bool,
    role: Option<&'static str>,
}

impl Default for Alert {
    fn default() -> Self {
        Alert {
            variant: AlertVariant::Default,
            title: String::new(),
            description: None,
            action: None,
            close_button: true,
            role: None,
        }
    }
}

impl Alert {
    /// A default-toned alert with the given title, showing its close control.
    pub fn new(title: impl Into<String>) -> Alert {
        Alert {
            title: title.into(),
            ..Alert::default()
        }
    }

    /// Sets the tone: color pair, icon and role.
    pub fn variant(mut self, variant: AlertVariant) -> Alert {
        self.variant = variant;
        self
    }

    /// Adds the muted second line under the title.
    pub fn description(mut self, description: impl Into<String>) -> Alert {
        self.description = Some(description.into());
        self
    }

    /// Adds an action row (buttons or links) under the content. Compose it
    /// yourself from [`button`](crate::button) elements — the slot never nests
    /// press targets of its own, like beUI's `AlertAction`.
    pub fn action(mut self, action: El) -> Alert {
        self.action = Some(action);
        self
    }

    /// Shows or hides the round dismiss control. Default: shown.
    pub fn close_button(mut self, close_button: bool) -> Alert {
        self.close_button = close_button;
        self
    }

    /// Overrides the semantic role (beUI defaults to `alert` for warning and
    /// destructive, `status` for the rest).
    pub fn role(mut self, role: &'static str) -> Alert {
        self.role = Some(role);
        self
    }
}

/// Renders a beUI alert. Attach the returned element while the alert should
/// show and drop it when it should not — the enter plays on attach and the
/// fold-away plays on removal:
///
/// ```rust,ignore
/// let mut stack = col().gap(12.0).w(420.0);
/// if s.alert_open {
///     stack = stack.child(alert(
///         Alert::new("A little heads up")
///             .variant(AlertVariant::Info)
///             .description("Your changes are saved automatically as you work."),
///         |s: &mut App| s.alert_open = false,
///         &t,
///     ));
/// }
/// ```
pub fn alert<S: 'static>(cfg: Alert, on_dismiss: impl Fn(&mut S) + 'static, t: &BeuiTheme) -> El {
    let (fill, tone) = colors(cfg.variant, t);
    let role = cfg.role.unwrap_or_else(|| cfg.variant.role());

    // The surface: eases in from 6 pt above while fading, folds back up and
    // away on removal, and holds its slot in flow so the stack's seam closes
    // smoothly under it instead of popping (beUI's `layout` + `originY: 0`).
    let surface_fx = Transition::offset(0.0, -TRAVEL)
        .combined(Transition::opacity())
        .hold_layout();

    // Icon slot: a variant change swaps the keyed icon — the outgoing one
    // lifts 4 pt up while shrinking to 0.9 (the slot's child_exit), the
    // incoming one rises from 4 pt below (its own transition), overlapping in
    // place like beUI's `popLayout`.
    let icon_in = Transition::offset(0.0, ICON_TRAVEL).combined(Transition::scale(ICON_SCALE));
    let icon_out = Transition::offset(0.0, -ICON_TRAVEL).combined(Transition::scale(ICON_SCALE));
    let icon_slot = el()
        .key("alert-icon")
        .size(ICON, ICON)
        .mt(2.0)
        .child_exit(icon_out)
        .child_exit_motion(ICON_EXIT)
        .child(
            icon(cfg.variant, tone)
                .transition(icon_in)
                .transition_motion(ICON_ENTER, ICON_EXIT),
        );

    let mut content = col()
        .key("alert-content")
        .gap(STACK_GAP)
        .grow(1.0)
        .child(
            text(cfg.title)
                .key("alert-title")
                .font(TITLE)
                .color(tone),
        );
    if let Some(description) = cfg.description {
        content = content.child(
            text(description)
                .key("alert-description")
                .font(DESCRIPTION)
                .color(t.text_secondary),
        );
    }
    if let Some(action) = cfg.action {
        content = content.child(el().key("alert-action").mt(ACTION_LEAD).child(action));
    }

    let mut inner = row().key("alert-row").gap(ROW_GAP).items_start().w_full();
    inner = inner.child(icon_slot).child(content);
    if cfg.close_button {
        inner = inner.child(close_button::<S>(on_dismiss, t));
    }

    el()
        .key("alert")
        .role(role)
        .w_full()
        .py(PAD)
        .px(PAD)
        .radius(RADIUS)
        .fill(fill)
        .transition(surface_fx)
        .transition_motion(ENTER, EXIT)
        .child(inner)
}

/// The round dismiss control (`size-8 rounded-full`, hover wash, `whileTap`
/// dip to 0.94), with the X rebuilt from two crossed bars.
fn close_button<S: 'static>(on_dismiss: impl Fn(&mut S) + 'static, t: &BeuiTheme) -> El {
    let arm = |key: &'static str, rad: f32| {
        el()
            .key(key)
            .absolute(3.5, 7.15)
            .size(9.0, 1.7)
            .radius(0.85)
            .fill(t.text_secondary)
            .rotate(rad)
    };
    el()
        .key("alert-close")
        .role("button")
        .label("Dismiss alert")
        .size(CLOSE, CLOSE)
        .radius(CLOSE / 2.0)
        .center()
        .hover_fill(t.hover)
        .press_scale(0.94)
        .on_press(move |s: &mut S| on_dismiss(s))
        .child(
            el()
                .key("alert-close-x")
                .size(ICON, ICON)
                .child(arm("alert-close-arm-a", std::f32::consts::FRAC_PI_4))
                .child(arm("alert-close-arm-b", -std::f32::consts::FRAC_PI_4)),
        )
}

/// One status icon, rebuilt from a ring and bars so no font glyphs are
/// involved. Drawn in a 16 × 16 box in the variant's tone.
fn icon(variant: AlertVariant, tone: Color) -> El {
    match variant {
        AlertVariant::Default | AlertVariant::Info => info_icon("alert-icon", tone),
        AlertVariant::Success => check_icon(tone),
        AlertVariant::Warning => triangle_icon(tone),
        AlertVariant::Destructive => exclaim_circle_icon(tone),
    }
}

/// lucide `Info`: a ring, a dot and a stem.
fn info_icon(key: &'static str, tone: Color) -> El {
    el()
        .key(format!("{key}-{}", "info"))
        .size(ICON, ICON)
        .child(
            el()
                .key("alert-icon-ring")
                .absolute(0.0, 0.0)
                .size(ICON, ICON)
                .radius(ICON / 2.0)
                .border(STROKE, tone),
        )
        .child(
            el()
                .key("alert-icon-dot")
                .absolute(7.1, 3.9)
                .size(1.8, 1.8)
                .radius(0.9)
                .fill(tone),
        )
        .child(
            el()
                .key("alert-icon-stem")
                .absolute(7.1, 7.1)
                .size(1.8, 5.0)
                .radius(0.9)
                .fill(tone),
        )
}

/// lucide `CheckCircle2`: a ring with a check built from two rotated bars.
fn check_icon(tone: Color) -> El {
    el()
        .key("alert-icon-success")
        .size(ICON, ICON)
        .child(
            el()
                .key("alert-icon-ring")
                .absolute(0.0, 0.0)
                .size(ICON, ICON)
                .radius(ICON / 2.0)
                .border(STROKE, tone),
        )
        .child(
            el()
                .key("alert-icon-check-short")
                .absolute(3.7, 8.85)
                .size(3.2, 1.7)
                .radius(0.85)
                .fill(tone)
                .rotate(std::f32::consts::FRAC_PI_4),
        )
        .child(
            el()
                .key("alert-icon-check-long")
                .absolute(5.3, 7.35)
                .size(7.4, 1.7)
                .radius(0.85)
                .fill(tone)
                .rotate(-std::f32::consts::FRAC_PI_4),
        )
}

/// lucide `TriangleAlert`: a three-bar triangle outline with an exclamation.
fn triangle_icon(tone: Color) -> El {
    // Equilateral-ish shell: apex (8.0, 2.2), base (2.2, 13.6)–(13.8, 13.6).
    let side = |key: &'static str, x: f32, y: f32, rad: f32| {
        el()
            .key(key)
            .absolute(x, y)
            .size(12.8, 1.6)
            .radius(0.8)
            .fill(tone)
            .rotate(rad)
    };
    el()
        .key("alert-icon-warning")
        .size(ICON, ICON)
        .child(side("alert-icon-side-l", -1.3, 7.1, 116.95_f32.to_radians()))
        .child(side("alert-icon-side-r", 4.5, 7.1, 63.05_f32.to_radians()))
        .child(
            el()
                .key("alert-icon-side-b")
                .absolute(2.2, 12.8)
                .size(11.6, 1.6)
                .radius(0.8)
                .fill(tone),
        )
        .child(
            el()
                .key("alert-icon-bang")
                .absolute(7.15, 5.8)
                .size(1.7, 4.4)
                .radius(0.85)
                .fill(tone),
        )
        .child(
            el()
                .key("alert-icon-bang-dot")
                .absolute(7.15, 10.9)
                .size(1.7, 1.7)
                .radius(0.85)
                .fill(tone),
        )
}

/// lucide `AlertCircle`: a ring with an exclamation.
fn exclaim_circle_icon(tone: Color) -> El {
    el()
        .key("alert-icon-destructive")
        .size(ICON, ICON)
        .child(
            el()
                .key("alert-icon-ring")
                .absolute(0.0, 0.0)
                .size(ICON, ICON)
                .radius(ICON / 2.0)
                .border(STROKE, tone),
        )
        .child(
            el()
                .key("alert-icon-bang")
                .absolute(7.1, 4.2)
                .size(1.8, 4.6)
                .radius(0.9)
                .fill(tone),
        )
        .child(
            el()
                .key("alert-icon-bang-dot")
                .absolute(7.1, 10.0)
                .size(1.8, 1.8)
                .radius(0.9)
                .fill(tone),
        )
}

/// Resolves (surface fill, title/icon tone) for the variant — beUI's
/// `VARIANT_CLASS`: a 5 % tint of the tone with the tone itself for text.
fn colors(variant: AlertVariant, t: &BeuiTheme) -> (Color, Color) {
    match variant {
        AlertVariant::Default => (t.card, t.text),
        AlertVariant::Info => (t.accent.alpha(0.05), t.accent),
        AlertVariant::Success => (t.success.alpha(0.05), t.success_text),
        AlertVariant::Warning => (t.warning.alpha(0.05), t.warning_text),
        AlertVariant::Destructive => (t.danger.alpha(0.05), t.danger),
    }
}

#[cfg(test)]
mod tests {
    use rune::{Cx, El, Env, Runtime, col, el};

    use super::*;
    use crate::theme::theme;

    #[derive(Default)]
    struct S {
        variant: AlertVariant,
        mounted: bool,
        open: bool,
    }

    fn t() -> BeuiTheme {
        theme(false)
    }

    /// The anatomy view: one info alert in a 360 pt-wide stack.
    fn view_anatomy(s: &S, _: &mut Cx<S>) -> El {
        let t = t();
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(
                col().w(360.0).child(
                    alert(
                        Alert::new("A little heads up")
                            .variant(s.variant)
                            .description("Your changes are saved automatically as you work."),
                        |_: &mut S| {},
                        &t,
                    ),
                ),
            )
    }

    /// The dismiss view: the alert above a static slab, so the test can watch
    /// the seam close under the folding surface.
    fn view_dismiss(s: &S, _: &mut Cx<S>) -> El {
        let t = t();
        let mut stack = col().w(360.0).gap(12.0);
        if s.open {
            stack = stack.child(alert(
                Alert::new("A little heads up")
                    .variant(AlertVariant::Info)
                    .description("Your changes are saved automatically as you work."),
                |s: &mut S| s.open = false,
                &t,
            ));
        }
        stack.child(
            el()
                .key("below")
                .w_full()
                .h(24.0)
                .radius(6.0)
                .fill(t.control_track),
        )
    }

    /// The mount view: the alert only exists once `mounted` is true, plus two
    /// test-only controls to flip it on and swap its variant.
    fn view_mount(s: &S, _: &mut Cx<S>) -> El {
        let t = t();
        let mut stack = col().w(360.0).gap(12.0);
        if s.mounted {
            stack = stack.child(alert(
                Alert::new("A little heads up")
                    .variant(s.variant)
                    .description("Your changes are saved automatically as you work."),
                |_: &mut S| {},
                &t,
            ));
        }
        stack
            .child(
                el()
                    .key("mount")
                    .size(64.0, 24.0)
                    .radius(6.0)
                    .fill(t.card)
                    .role("button")
                    .label("Mount")
                    .on_press(|s: &mut S| s.mounted = true),
            )
            .child(
                el()
                    .key("cycle")
                    .size(64.0, 24.0)
                    .radius(6.0)
                    .fill(t.card)
                    .role("button")
                    .label("Cycle")
                    .on_press(|s: &mut S| s.variant = AlertVariant::Success),
            )
    }

    /// The role views: warning tone, an explicit role override, and no close
    /// control.
    fn view_warning(_: &S, _: &mut Cx<S>) -> El {
        let t = t();
        col().w_full().h_full().center().fill(t.bg).child(
            col()
                .w(360.0)
                .child(alert(Alert::new("Careful there").variant(AlertVariant::Warning), |_: &mut S| {}, &t)),
        )
    }

    fn view_override(_: &S, _: &mut Cx<S>) -> El {
        let t = t();
        col().w_full().h_full().center().fill(t.bg).child(
            col().w(360.0).child(
                alert(
                    Alert::new("Careful there")
                        .variant(AlertVariant::Warning)
                        .role("status"),
                    |_: &mut S| {},
                    &t,
                ),
            ),
        )
    }

    fn view_no_close(s: &S, _: &mut Cx<S>) -> El {
        let t = t();
        col().w_full().h_full().center().fill(t.bg).child(
            col().w(360.0).child(
                alert(
                    Alert::new("Quiet notice").variant(s.variant).close_button(false),
                    |_: &mut S| {},
                    &t,
                ),
            ),
        )
    }

    fn listed(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        rt.presented(key).unwrap().0
    }

    #[test]
    fn the_surface_rows_icon_title_description_and_a_dismiss_control() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                variant: AlertVariant::Info,
                ..S::default()
            },
            view_anatomy,
            (420.0, 200.0),
            env,
        );
        rt.frame(0.0);
        let t = t();

        let surface = listed(&rt, "alert").expect("the alert mounts");
        assert_eq!(surface.role, "status", "info informs, it does not interrupt");
        assert!((surface.radius - RADIUS).abs() < 0.01, "rounded-2xl");
        assert_eq!(
            surface.fill, t.accent.alpha(0.05),
            "info tints the surface with 5% accent"
        );

        let title = listed(&rt, "alert-title").expect("the title mounts");
        assert_eq!(title.text.as_deref(), Some("A little heads up"));
        let description = listed(&rt, "alert-description").expect("the description mounts");
        assert_eq!(
            description.text.as_deref(),
            Some("Your changes are saved automatically as you work.")
        );

        assert!(
            listed(&rt, "alert-icon").is_some() && listed(&rt, "alert-icon-info").is_some(),
            "the info icon is drawn"
        );

        let close = listed(&rt, "alert-close").expect("the dismiss control mounts");
        assert_eq!(close.role, "button");
        assert_eq!(close.label.as_deref(), Some("Dismiss alert"));
        assert!(
            (close.rect[2] - CLOSE).abs() < 0.5 && (close.rect[3] - CLOSE).abs() < 0.5,
            "the close control is size-8: {:?}",
            close.rect
        );
    }

    #[test]
    fn dismissing_folds_the_surface_away_and_the_stack_closes_the_seam() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                open: true,
                ..S::default()
            },
            view_dismiss,
            (420.0, 260.0),
            env,
        );
        rt.frame(0.0);

        let slab_y = rect(&rt, "below")[1];
        let alert_h = rect(&rt, "alert")[3];

        let (x, y) = rt.find("alert-close").expect("the close control is pressable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..2 {
            rt.frame(1.0 / 60.0);
        }

        let leaving = listed(&rt, "alert").expect("the surface plays its exit");
        assert!(leaving.exiting, "the runtime keeps it listed while it folds");
        assert!(leaving.opacity < 1.0, "it fades as it folds: {}", leaving.opacity);
        let slab_mid = rect(&rt, "below")[1];
        assert!(
            slab_mid < slab_y,
            "the seam is already closing: {slab_y} → {slab_mid}"
        );

        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            listed(&rt, "alert").is_none(),
            "the surface unmounts after the exit settles"
        );
        let slab_end = rect(&rt, "below")[1];
        assert!(
            slab_end < slab_y - alert_h - 6.0,
            "the slab lands where the alert used to be: {slab_y} → {slab_end}"
        );
    }

    #[test]
    fn attaching_eases_the_surface_in_and_a_variant_swap_crossfades_the_icon() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_mount, (420.0, 260.0), env);
        rt.frame(0.0);
        assert!(listed(&rt, "alert").is_none(), "nothing is mounted yet");

        let (x, y) = rt.find("mount").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        let arriving = listed(&rt, "alert").expect("the surface mounts on attach");
        assert!(
            arriving.opacity < 1.0,
            "it is still fading in: {}",
            arriving.opacity
        );
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
        let settled = listed(&rt, "alert").unwrap();
        assert!(
            (settled.opacity - 1.0).abs() < 0.02,
            "the enter settles at full presence: {}",
            settled.opacity
        );

        let (x, y) = rt.find("cycle").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..2 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            listed(&rt, "alert-icon-success").is_some(),
            "the success icon rises in"
        );
        let outgoing = listed(&rt, "alert-icon-info").expect("the info icon plays its exit");
        assert!(outgoing.exiting, "the old icon is still listed while it lifts");
        assert!(outgoing.opacity < 1.0, "and it fades as it lifts");
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            listed(&rt, "alert-icon-info").is_none(),
            "the old icon unmounts after the crossfade"
        );
    }

    #[test]
    fn roles_follow_the_variant_and_the_close_control_is_optional() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };

        let mut rt = Runtime::new(S::default(), view_warning, (420.0, 200.0), env);
        rt.frame(0.0);
        assert_eq!(
            listed(&rt, "alert").unwrap().role,
            "alert",
            "warning interrupts"
        );

        let mut rt = Runtime::new(S::default(), view_override, (420.0, 200.0), env);
        rt.frame(0.0);
        assert_eq!(
            listed(&rt, "alert").unwrap().role,
            "status",
            "the override wins over the variant default"
        );

        let mut rt = Runtime::new(
            S {
                variant: AlertVariant::Default,
                ..S::default()
            },
            view_no_close,
            (420.0, 200.0),
            env,
        );
        rt.frame(0.0);
        assert!(
            listed(&rt, "alert-close").is_none(),
            "close_button(false) leaves just the content row"
        );
    }
}
