//! The beUI `Tooltip`, ported from React + Motion + Floating UI to a Rune
//! element builder.
//!
//! beUI composes its label from three parts: a provider (`TooltipProvider` —
//! the shared timing plus the one-label-at-a-time rule, kept as module
//! globals), a trigger whose listeners are attached to the caller's element
//! rather than a wrapper, and portaled content — a Floating UI positioner with
//! flip, shift and arrow middleware around a surface that fades and scales in
//! on 0.18 s of `EASE_OUT` and out on 0.12 s. Rune folds most of that into
//! primitives this port rides directly:
//!
//! - [`El::anchored`] places the surface as an out-of-flow overlay on a keyed
//!   element; flip, alignment flip and the 8-point window clamp are Floating
//!   UI's `flip` / `shift` middlewares natively, and the gap is the
//!   `sideOffset`.
//! - [`El::raise`] paints and takes input above the rest of the window — the
//!   portal's `z-[10002]`.
//! - [`El::hover_delays`] + [`El::on_hover_change`] carry the hover path: the
//!   open delay, the close delay and Rune's descendant-inclusive hover give
//!   the hoverable content for free, because the surface mounts as the
//!   trigger's own out-of-flow child (moving onto it is not a leave).
//! - A keyboard focus is already keyboard-only in Rune — pointer presses run
//!   `on_press` without focusing a control, AppKit's rules — so beUI's
//!   `watchModality` guard is native, and the focus reveal opens without a
//!   flight through [`Tx::instant`].
//! - The press dismiss and its suppression ride [`El::on_pressing_change`]
//!   (strictly passive, so it composes with the caller's own `on_press`), and
//!   the window-blur close rides [`El::on_window_focus`] on the surface, which
//!   is only mounted while the label is open.
//!
//! The provider becomes a caller-owned [`TooltipShared`] store: the timing
//! knobs, the skip window after a close, the one-label-at-a-time registry and
//! each trigger's display state, so a row of tooltips handed the same store
//! behaves like beUI's toolbar labels — one on screen at a time, the next one
//! opening instantly while the window is warm. The store's per-key display
//! state is what the views read at build time; the handlers mutate it and let
//! the commit rebuild.
//!
//! beUI's pointer corridor — the `graceArea` polygon between the exit point
//! and the target box — becomes temporal: the leave delay holds the label
//! while the pointer crosses the gap onto the surface. A slow crossing can
//! still close it, and a close away from the surface waits the grace out —
//! the geometric corridor is deferred until element rects are readable from
//! handlers.
//!
//! One runtime interaction worth naming: a commit nothing in this frame's
//! input asked for shows what it brings in its final state. The delayed
//! hover's report arrives from a timer, so on this runtime the hover-open's
//! entrance lands whole instead of fading in — the surface's enter curve
//! stays wired (`transition_motion`), and opens that ride an input-caused
//! commit play it; the store marks a warm or keyboard open `instant`, and the
//! view mounts those on the instant curve so they never animate. Exits are
//! unaffected — leaving fades, and a keyboard close snaps shut.
//!
//! Deferred with notes: `followCursor` (a pointer-following anchor needs the
//! virtual-element bridge; [`El::anchored_rect`] composes explicit-rect
//! labels at the call site), `anchorRef` / `anchorPoint` (same bridge — chart
//! cells compose their own anchored surface), the touch tap-toggle (it owns
//! `on_press`; the tap-when-open close still lands through
//! [`El::on_pressing_change`]), the global Escape hook (Rune key handlers are
//! focus-scoped, so Escape dismisses while the trigger holds focus — a
//! window-level hook composes at the call site through `AppSpec::on_key`),
//! the trigger's own `described_by` / hover knobs (the tooltip owns them;
//! richer composition chains at the call site), the anchor-following arrow
//! (the port centres the arrow on the surface's edge, which beUI's arrow
//! middleware does too whenever the anchor is centred; the clamped follow and
//! the pill-end tangent paths are deferred), the arrow stroke's blended
//! border-over-background colour (the port strokes the border colour
//! directly), the empty-content passthrough (beUI's shorthand returns the
//! children unchanged — the caller guards it here) and the surface's own
//! `text-xs` (the content element brings its style; the gallery mirrors
//! beUI's 12/500).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune::tok::type_;
use rune::{
    Align, Color, Curve, Easing, Effect, El, Key, KeyEvent, LineCap, Shadow, Shape, Side,
    TextStyle, Transition, Tx, Vec2, canvas, col, el, text,
};

use crate::theme::BeuiTheme;

// ── beUI's constants, verbatim ──────────────────────────────────────────────

/// beUI's `EASE_OUT` — `cubic-bezier(0.16, 1, 0.3, 1)` (lib/ease.ts).
const EASE_OUT: Easing = Easing::cubic(0.16, 1.0, 0.3, 1.0);
/// beUI's surface enter tween (`ENTER { duration: 0.18, ease: EASE_OUT }`).
const ENTER: Curve = Curve::Tween {
    duration: 0.18,
    easing: EASE_OUT,
};
/// beUI's surface exit tween (`EXIT { duration: 0.12, ease: EASE_OUT }`).
const EXIT: Curve = Curve::Tween {
    duration: 0.12,
    easing: EASE_OUT,
};
/// beUI's reduced-motion fade (`INSTANT` becomes the short fade; the surface's
/// exit duration doubles as it).
const FADE: Curve = Curve::Tween {
    duration: 0.12,
    easing: EASE_OUT,
};

/// Surface text (`text-xs font-medium` — 12/500 with the 16 px line).
const TOOLTIP_TEXT: TextStyle = TextStyle {
    size: 12.0,
    weight: 500.0,
    line_height: 16.0,
    tracking: 0.0,
    ..type_::BODY
};

/// Surface radius (`rounded-[13px]` — half a one-line tooltip's height, so
/// one line reads as a pill and taller content gets rounded corners).
const SURFACE_RADIUS: f32 = 13.0;
/// Surface padding (`px-3 py-1`).
const SURFACE_PX: f32 = 12.0;
const SURFACE_PY: f32 = 4.0;
/// Surface width cap (`max-w-[min(20rem,calc(100vw-16px))]`; the window
/// clamp is the anchored overlay's own 8-point margin).
const SURFACE_MAX_W: f32 = 320.0;
/// beUI's shadow (`shadow-[0_8px_24px_-8px_rgb(0_0_0/0.16)]`).
const SHADOW: Shadow = Shadow {
    x: 0.0,
    y: 8.0,
    blur: 24.0,
    spread: -8.0,
    color: Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.16,
    },
    inset: false,
};

/// Default gap between the anchor and the surface (beUI's
/// `offset(sideOffset ?? 8)`).
const DEFAULT_SIDE_OFFSET: f32 = 8.0;
/// The arrow's edge pin: `left, top, right, bottom` insets, `None` leaving an
/// edge free.
type Pin = (Option<f32>, Option<f32>, Option<f32>, Option<f32>);

/// The arrow's 12 pt box (beUI's `ARROW_SIZE`) and how far its tip reaches
/// past the border's inner edge (beUI's `ARROW_REACH`).
const ARROW_SIZE: f32 = 12.0;
const ARROW_REACH: f32 = 6.0;

// ── the provider store ──────────────────────────────────────────────────────

/// beUI's `TooltipProvider` timing, in seconds. Defaults mirror beUI's:
/// a hover opens after 120 ms, closes as soon as the pointer leaves, and the
/// next label opens instantly for 300 ms after one closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipTiming {
    /// Delay before a hover opens a label (beUI's `delay: 120`). A keyboard
    /// focus never waits.
    pub delay: f32,
    /// Delay before a label closes once the pointer has left it (beUI's
    /// `closeDelay: 0`).
    pub close_delay: f32,
    /// After one label closes, others open instantly for this long (beUI's
    /// `skipDelay: 300`).
    pub skip_delay: f32,
}

impl Default for TooltipTiming {
    fn default() -> TooltipTiming {
        TooltipTiming {
            delay: 0.12,
            close_delay: 0.0,
            skip_delay: 0.3,
        }
    }
}

/// The provider store: beUI's `TooltipProvider` timing plus the module
/// globals' registry — which label is on screen, whether the window is still
/// warm from a close, and the press suppression — as a caller-owned
/// `Arc<Mutex<..>>` cell (the toast board's shape). Hand the same store to a
/// row of tooltips and they behave like beUI's toolbar: one label on screen
/// at a time, the next opening instantly while the window is warm. Cloning is
/// cheap (the `Arc` under the hood), so the handlers capture their own copy.
#[derive(Clone)]
pub struct TooltipShared {
    inner: Arc<Mutex<SharedInner>>,
}

/// The label on screen: its trigger key, how it opened (a keyboard focus
/// closes without a flight), and where the pointer is — the trigger, the
/// surface, or neither (beUI's corridor, held open by whichever box still
/// has the pointer).
#[derive(Debug)]
struct Current {
    key: String,
    keyboard: bool,
    trigger_hover: bool,
    surface_hover: bool,
}

/// One trigger's display state: whether the label shows, and whether its
/// entrance must land without a flight (a warm hand-off or a keyboard
/// reveal) — the views turn that into the mount's own instant curve, which
/// lands at once whatever commit kind the runtime gave the frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct OpenState {
    open: bool,
    instant: bool,
}

#[derive(Debug, Default)]
struct SharedInner {
    timing: TooltipTiming,
    /// The label on screen, if any.
    current: Option<Current>,
    /// The trigger a press sent its label away from: hovering it again stays
    /// refused until the pointer leaves (beUI's `suppressed`).
    suppressed: Option<String>,
    /// The runtime clock reading of the last close — the skip window's origin
    /// (beUI's `lastClosedAt`).
    last_closed_at: f64,
    /// Per-trigger display state the views read at build time.
    open: HashMap<String, OpenState>,
}

/// What an open request did: nothing (the label is already showing, or the
/// press suppression refuses it), or it opened — `instant` says the commit
/// must land without a flight (a warm hand-off or a keyboard reveal).
#[derive(Debug, PartialEq)]
enum Opened {
    Already,
    Now { instant: bool },
}

/// What a close request did: nothing (the label was not showing), or it
/// closed — `instant` says the exit must not play (a keyboard close).
#[derive(Debug, PartialEq)]
enum Closed {
    Unchanged,
    Now { instant: bool },
}

impl Default for TooltipShared {
    fn default() -> TooltipShared {
        TooltipShared::new()
    }
}

impl TooltipShared {
    /// A provider with beUI's default timing.
    pub fn new() -> TooltipShared {
        TooltipShared {
            inner: Arc::new(Mutex::new(SharedInner {
                timing: TooltipTiming::default(),
                ..SharedInner::default()
            })),
        }
    }

    /// Replaces the provider timing (beUI's `TooltipProvider` props).
    pub fn timing(self, timing: TooltipTiming) -> TooltipShared {
        if let Ok(mut g) = self.inner.lock() {
            g.timing = timing;
        }
        self
    }

    /// Whether this trigger's label is showing right now.
    pub fn is_open(&self, key: &str) -> bool {
        self.lock().open.get(key).is_some_and(|s| s.open)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SharedInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The display state and provider timing a view reads at build time.
    fn view(&self, key: &str) -> (OpenState, TooltipTiming) {
        let g = self.lock();
        (
            g.open.get(key).copied().unwrap_or(OpenState::default()),
            g.timing,
        )
    }

    /// Opens `key`'s label, closing whoever holds the screen — beUI's
    /// `requestOpen` / `openNow`. `keyboard` is the focus path: it ignores the
    /// press suppression and never waits. Returns whether the mount must land
    /// instantly (a warm hand-off, a keyboard reveal).
    fn open_for(&self, key: &str, now: f64, keyboard: bool, trigger_hover: bool) -> Opened {
        let mut g = self.lock();
        if !keyboard && g.suppressed.as_deref() == Some(key) {
            // Hovering a control the pointer just pressed stays refused until
            // the pointer leaves it (beUI's `suppressed`).
            return Opened::Already;
        }
        if let Some(state) = g.open.get_mut(key)
            && state.open
        {
            if let Some(cur) = &mut g.current
                && cur.key == key
            {
                cur.keyboard |= keyboard;
                cur.trigger_hover |= trigger_hover;
            }
            return Opened::Already;
        }
        // Warm: another label is still showing (the pointer is crossing to
        // this one), or one closed a moment ago. Either way, skip the delay
        // and the fade (beUI's `warm`).
        let instant = keyboard
            || g.current.is_some()
            || now - g.last_closed_at < f64::from(g.timing.skip_delay);
        if let Some(cur) = g.current.take() {
            // The label being replaced leaves at once, so two never show
            // together (beUI's `current.close()`); its own observer callback,
            // if it registered one, is not run by this store.
            g.open.insert(cur.key, OpenState::default());
        }
        g.current = Some(Current {
            key: key.to_string(),
            keyboard,
            trigger_hover,
            surface_hover: false,
        });
        g.suppressed = None;
        g.open.insert(
            key.to_string(),
            OpenState {
                open: true,
                instant,
            },
        );
        Opened::Now { instant }
    }

    /// The pointer reached `key`'s surface (the anchored label is mounted out
    /// of flow, outside the trigger's own hover chain, so it reports its own
    /// hover): hold the label open.
    fn surface_enter(&self, key: &str) {
        let mut g = self.lock();
        if let Some(cur) = &mut g.current
            && cur.key == key
        {
            cur.surface_hover = true;
        }
    }

    /// The pointer left `key`'s trigger — or its focus moved on. Ends the
    /// press suppression, then closes unless the pointer is already on the
    /// surface (beUI's corridor holding the label through the crossing).
    fn leave_for(&self, key: &str, now: f64) -> Closed {
        let mut g = self.lock();
        if g.suppressed.as_deref() == Some(key) {
            g.suppressed = None;
        }
        let held_elsewhere = g
            .current
            .as_ref()
            .is_some_and(|c| c.key == key && c.surface_hover);
        if held_elsewhere {
            if let Some(cur) = &mut g.current
                && cur.key == key
            {
                cur.trigger_hover = false;
            }
            return Closed::Unchanged;
        }
        self.close_locked(&mut g, key, now)
    }

    /// The pointer left `key`'s surface: close unless the pointer is back on
    /// the trigger (the corridor back).
    fn surface_leave(&self, key: &str, now: f64) -> Closed {
        let mut g = self.lock();
        if let Some(cur) = &mut g.current
            && cur.key == key
        {
            cur.surface_hover = false;
        }
        let held_elsewhere = g
            .current
            .as_ref()
            .is_some_and(|c| c.key == key && c.trigger_hover);
        if held_elsewhere {
            return Closed::Unchanged;
        }
        self.close_locked(&mut g, key, now)
    }

    /// The shared close body: the label leaves, the keyboard flag decides the
    /// exit's flight, the skip window's origin lands.
    fn close_locked(&self, g: &mut SharedInner, key: &str, now: f64) -> Closed {
        if !g.open.get(key).is_some_and(|s| s.open) {
            return Closed::Unchanged;
        }
        let instant = g
            .current
            .as_ref()
            .is_some_and(|c| c.key == key && c.keyboard);
        g.open.insert(key.to_string(), OpenState::default());
        if g.current.as_ref().is_some_and(|c| c.key == key) {
            g.last_closed_at = now;
            g.current = None;
        }
        Closed::Now { instant }
    }

    /// The plain close — beUI's `close`, the window-blur path: no suppression
    /// bookkeeping, the exit plays.
    fn close_for(&self, key: &str, now: f64) -> Closed {
        let mut g = self.lock();
        self.close_locked(&mut g, key, now)
    }

    /// A press landed on `key`'s trigger — beUI's `onDown`: the label goes at
    /// once and stays away until the pointer leaves. Returns whether a label
    /// was dismissed.
    fn press_for(&self, key: &str, now: f64) -> bool {
        let mut g = self.lock();
        g.suppressed = Some(key.to_string());
        if g.open.get(key).is_some_and(|s| s.open) {
            g.open.insert(key.to_string(), OpenState::default());
            if g.current.as_ref().is_some_and(|c| c.key == key) {
                g.last_closed_at = now;
                g.current = None;
            }
            true
        } else {
            false
        }
    }
}

// ── the builder ─────────────────────────────────────────────────────────────

/// Knobs for [`tooltip`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct Tooltip {
    /// The trigger's key — also the anchor the surface hangs from. Overwrites
    /// the trigger element's own key; give every tooltip in a view a distinct
    /// one.
    key: String,
    /// The trigger element, handed in as beUI's shorthand children. The
    /// tooltip owns its hover, focus-within, key and pressing knobs.
    trigger: El,
    /// The label body (beUI's `content`).
    content: El,
    /// Preferred side of the anchor (beUI's `side`); the anchored overlay
    /// flips when there is no room.
    side: Side,
    /// Alignment along the chosen side (beUI's `align`).
    align: Align,
    /// Gap between the anchor and the surface (beUI's `sideOffset`).
    side_offset: Option<f32>,
    /// Draw an arrow pointing at the anchor (beUI's `arrow`).
    arrow: bool,
    /// Hover open delay, overriding the provider's (beUI's `delay`).
    delay: Option<f32>,
    /// Hover close delay, overriding the provider's (beUI's `closeDelay`).
    close_delay: Option<f32>,
    /// Never show (beUI's `disabled`).
    disabled: bool,
    /// Use the label as the trigger's accessible name rather than its
    /// description (beUI's `asLabel`); pairs with [`Tooltip::label_text`].
    as_label: bool,
    /// The accessible name for `as_label` mode — the surface is hidden from
    /// the tree, so the name lives apart from it (beUI's hidden label span).
    label_text: Option<String>,
    /// Pins the display (beUI's controlled `open`): `Some(true)` shows it
    /// whatever the pointer does, `Some(false)` never shows it, `None` follows
    /// hover and focus.
    open: Option<bool>,
    /// beUI's reduced-motion branch: entrances and exits fade only.
    reduce_motion: bool,
}

impl Tooltip {
    /// A tooltip on `trigger` carrying `content`. The trigger element keeps
    /// its place and layout; the label mounts as its out-of-flow child.
    pub fn new(trigger: El, content: El) -> Tooltip {
        Tooltip {
            key: "tooltip".to_string(),
            trigger,
            content,
            side: Side::Top,
            align: Align::Center,
            side_offset: None,
            arrow: false,
            delay: None,
            close_delay: None,
            disabled: false,
            as_label: false,
            label_text: None,
            open: None,
            reduce_motion: false,
        }
    }

    /// Names the trigger and its anchor (the default is `"tooltip"`).
    pub fn key(mut self, key: impl Into<String>) -> Tooltip {
        self.key = key.into();
        self
    }

    /// Preferred side of the anchor (beUI's `side`).
    pub fn side(mut self, side: Side) -> Tooltip {
        self.side = side;
        self
    }

    /// Alignment along the chosen side (beUI's `align`).
    pub fn align(mut self, align: Align) -> Tooltip {
        self.align = align;
        self
    }

    /// Gap between the anchor and the surface, in points (beUI's
    /// `sideOffset`; the default is 8).
    pub fn side_offset(mut self, side_offset: f32) -> Tooltip {
        self.side_offset = Some(side_offset);
        self
    }

    /// Draw an arrow pointing at the anchor (beUI's `arrow`).
    pub fn arrow(mut self, arrow: bool) -> Tooltip {
        self.arrow = arrow;
        self
    }

    /// Hover open delay in seconds, overriding the provider's (beUI's
    /// `delay`, 120 ms as `0.12`).
    pub fn delay(mut self, delay: f32) -> Tooltip {
        self.delay = Some(delay);
        self
    }

    /// Hover close delay in seconds, overriding the provider's (beUI's
    /// `closeDelay`).
    pub fn close_delay(mut self, close_delay: f32) -> Tooltip {
        self.close_delay = Some(close_delay);
        self
    }

    /// Never show, whatever the pointer does (beUI's `disabled`).
    pub fn disabled(mut self, disabled: bool) -> Tooltip {
        self.disabled = disabled;
        self
    }

    /// Use the label as the trigger's accessible name rather than its
    /// description (beUI's `asLabel`) — for icon-only controls whose only
    /// label is the tooltip. Pairs with [`Tooltip::label_text`]; without one
    /// the tooltip falls back to the description mode.
    pub fn as_label(mut self, as_label: bool) -> Tooltip {
        self.as_label = as_label;
        self
    }

    /// The accessible name for `as_label` mode (beUI's hidden label span).
    pub fn label_text(mut self, label_text: impl Into<String>) -> Tooltip {
        self.label_text = Some(label_text.into());
        self
    }

    /// Pins the display (beUI's controlled `open`): `Some(true)` shows the
    /// label whatever the pointer does, `Some(false)` never shows it, `None`
    /// follows hover and focus.
    pub fn open(mut self, open: Option<bool>) -> Tooltip {
        self.open = open;
        self
    }

    /// beUI's reduced-motion branch: entrances and exits fade only.
    pub fn reduce_motion(mut self, reduce_motion: bool) -> Tooltip {
        self.reduce_motion = reduce_motion;
        self
    }
}

/// Renders a beUI tooltip. `on_open_change` receives the next state whenever
/// the label really opens or closes (beUI's `onOpenChange`) — hover, focus,
/// Escape, a press and a replaced hand-off all route through it.
///
/// ```rust,ignore
/// tooltip(
///     Tooltip::new(trigger_el, text("More context").font(TOOLTIP_TEXT))
///         .key("save-tip")
///         .side(Side::Top)
///         .arrow(true),
///     &s.tips,
///     |_: &mut App, _| {},
///     &t,
/// )
/// ```
pub fn tooltip<S: 'static>(
    cfg: Tooltip,
    shared: &TooltipShared,
    on_open_change: impl Fn(&mut S, bool) + 'static,
    t: &BeuiTheme,
) -> El {
    let Tooltip {
        key,
        trigger,
        content,
        side,
        align,
        side_offset,
        arrow,
        delay,
        close_delay,
        disabled,
        as_label,
        label_text,
        open,
        reduce_motion,
    } = cfg;
    let on_open_change = Rc::new(on_open_change);
    let surface_key = format!("{key}.surface");
    let label_key = format!("{key}.label");
    let arrow_key = format!("{key}.arrow");
    let (state, provider) = shared.view(&key);
    let shown = open.unwrap_or(state.open) && !disabled;
    // The hover delays ride the provider's timing unless the tooltip
    // overrides it. The leave delay doubles as the corridor's stand-in: it
    // holds the label while the pointer crosses the gap onto the surface
    // (beUI's graceArea is geometric; this one is temporal).
    let enter = Duration::from_secs_f32(delay.unwrap_or(provider.delay).max(0.0));
    let leave = Duration::from_secs_f32(
        close_delay
            .unwrap_or(provider.close_delay)
            .max(CORRIDOR_GRACE),
    );

    // The trigger keeps its place and layout; the tooltip's handlers ride on
    // top of it (beUI's listeners on the trigger itself, so no wrapper element
    // sits between the control and its layout).
    let mut tip = trigger.key(key.clone()).hover_delays(enter, leave);
    {
        let shared = shared.clone();
        let on_open_change = Rc::clone(&on_open_change);
        let key = key.clone();
        tip = tip.on_hover_change(move |s: &mut S, inside, tx: &mut Tx| {
            if inside {
                if disabled {
                    return;
                }
                if let Opened::Now { instant } = shared.open_for(&key, tx.clock(), false, true) {
                    if instant {
                        tx.instant();
                    } else {
                        tx.animated();
                    }
                    on_open_change(s, true);
                }
            } else if let Closed::Now { instant } = shared.leave_for(&key, tx.clock()) {
                if instant {
                    tx.instant();
                } else {
                    tx.animated();
                }
                on_open_change(s, false);
            }
        });
    }
    {
        // The focus path: Rune only focuses a control from the keyboard,
        // assistive technology or an explicit request — pointer presses run
        // `on_press` without focusing — so a focus reveal is beUI's
        // keyboard-only reveal, and it opens without a flight.
        let shared = shared.clone();
        let on_open_change = Rc::clone(&on_open_change);
        let key = key.clone();
        tip = tip.chain_on_focus_within_change(move |s: &mut S, focused, tx: &mut Tx| {
            if focused {
                if disabled {
                    return;
                }
                if let Opened::Now { .. } = shared.open_for(&key, tx.clock(), true, false) {
                    tx.instant();
                    on_open_change(s, true);
                }
            } else if let Closed::Now { instant } = shared.leave_for(&key, tx.clock()) {
                if instant {
                    // A keyboard-held label closes the way it opened.
                    tx.instant();
                } else {
                    tx.animated();
                }
                on_open_change(s, false);
            }
        });
    }
    {
        // Escape is a key press, so the label goes at once (beUI's dismiss).
        // Rune key handlers are focus-scoped: this dismisses while the
        // trigger — or a control inside it — holds focus.
        let shared = shared.clone();
        let on_open_change = Rc::clone(&on_open_change);
        let key = key.clone();
        tip = tip.chain_on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Escape && shared.is_open(&key) {
                let _ = shared.leave_for(&key, tx.clock());
                tx.instant();
                on_open_change(s, false);
                true
            } else {
                false
            }
        });
    }
    {
        // A press dismisses the label and keeps it away until the pointer
        // leaves — hovering a control you just clicked should not bring it
        // back (beUI's `onDown`). Passive: the caller's own `on_press` keeps
        // running.
        let shared = shared.clone();
        let on_open_change = Rc::clone(&on_open_change);
        let key = key.clone();
        tip = tip.on_pressing_change(move |s: &mut S, pressing, tx: &mut Tx| {
            if pressing && shared.press_for(&key, tx.clock()) {
                tx.instant();
                on_open_change(s, false);
            }
        });
    }

    // beUI's aria wiring. The description mode names the surface while it is
    // mounted (the reference resolves to nothing once it unmounts); the label
    // mode names the trigger from a label that exists while the surface is
    // closed, so it lives apart from it.
    let labelled = as_label && label_text.is_some();
    if labelled {
        tip = tip.labelled_by(label_key.clone());
    } else if shown {
        tip = tip.described_by(surface_key.clone());
    }
    if labelled {
        tip = tip.child(
            // beUI's hidden label span: pinned, zero-sized, zero-opacity,
            // still in the accessibility tree (the toast board's sr-only
            // idiom).
            el().key(label_key)
                .size(0.0, 0.0)
                .opacity(0.0)
                .child(text(label_text.unwrap_or_default()).font(TOOLTIP_TEXT)),
        );
    }

    if shown {
        let gap = side_offset.unwrap_or(DEFAULT_SIDE_OFFSET);
        let origin = match side {
            Side::Top => Vec2::new(0.5, 1.0),
            Side::Bottom => Vec2::new(0.5, 0.0),
            Side::Left => Vec2::new(1.0, 0.5),
            Side::Right => Vec2::new(0.0, 0.5),
        };
        // beUI's surface variants: the pill fades and shrinks away to 0.97,
        // growing from the edge that faces the anchor. A label the store
        // opened instantly (a warm hand-off, a keyboard reveal) mounts on the
        // instant curve, so it lands at once whatever commit kind the frame
        // carries; under reduced motion the scale stays put and only the
        // fade plays.
        let hidden = if reduce_motion {
            Effect {
                opacity: 0.0,
                ..Effect::IDENTITY
            }
        } else {
            Effect {
                opacity: 0.0,
                scale: 0.97,
                anchor: origin,
                ..Effect::IDENTITY
            }
        };
        let enter_curve = if state.instant {
            Curve::Instant
        } else if reduce_motion {
            FADE
        } else {
            ENTER
        };
        let exit_curve = if reduce_motion { FADE } else { EXIT };
        let mut surface = col()
            .key(surface_key.clone())
            // Floating UI's positioner: the anchored overlay flips and shifts
            // natively; `raise` is the portal's z-index.
            .anchored(key.clone(), side, align, gap)
            .raise()
            .max_w(SURFACE_MAX_W)
            .radius(SURFACE_RADIUS)
            .fill(t.bg)
            .border(1.0, t.card_border)
            .box_shadow(SHADOW)
            .px(SURFACE_PX)
            .py(SURFACE_PY)
            .transition(Transition {
                insertion: hidden,
                removal: hidden,
                ..Transition::identity()
            })
            .transition_motion(enter_curve, exit_curve)
            .child(content);
        {
            // beUI's hoverable content: the anchored label mounts out of flow,
            // outside the trigger's own hover chain, so it reports its own
            // hover. Entering it holds the label (the corridor's held side);
            // leaving it closes unless the pointer is back on the trigger.
            let shared = shared.clone();
            let on_open_change = Rc::clone(&on_open_change);
            let key = key.clone();
            surface = surface.hover_delays(Duration::ZERO, leave).on_hover_change(
                move |s: &mut S, inside, tx: &mut Tx| {
                    if inside {
                        shared.surface_enter(&key);
                    } else if let Closed::Now { instant } = shared.surface_leave(&key, tx.clock()) {
                        if instant {
                            tx.instant();
                        } else {
                            tx.animated();
                        }
                        on_open_change(s, false);
                    }
                },
            );
        }
        if !labelled {
            // beUI's surface id: role tooltip, the described-by target.
            surface = surface.role("tooltip");
        } else {
            // beUI's aria-hidden in label mode: the trigger carries the name.
            surface = surface.a11y_hidden();
        }
        if arrow {
            surface = surface.child(arrow_layer(&arrow_key, side, t));
        }
        {
            // While open, a window that loses focus never reports the pointer
            // leaving (beUI's window blur listener). The surface is only
            // mounted while open, so the handler rides on it.
            let shared = shared.clone();
            let on_open_change = Rc::clone(&on_open_change);
            let key = key.clone();
            surface = surface.on_window_focus(move |s: &mut S, focused, tx: &mut Tx| {
                if !focused && let Closed::Now { .. } = shared.close_for(&key, tx.clock()) {
                    tx.animated();
                    on_open_change(s, false);
                }
            });
        }
        tip = tip.child(surface);
    }
    tip
}

/// The temporal stand-in for beUI's pointer corridor: the smallest leave
/// delay, long enough for a normal hand to cross the 8-point gap onto the
/// surface before the label starts leaving.
const CORRIDOR_GRACE: f32 = 0.14;

/// beUI's arrow (the positioner's `TooltipArrow`), rebuilt as a 12 pt canvas
/// pinned to the surface's edge: the tip pokes 5 points past the outer edge,
/// the two 45° sides meet the border's centre line, and the fill closes a
/// couple of points inside, hiding the stretch of border the arrow sits on.
/// Centred along the edge, the way beUI's arrow middleware centres it whenever
/// the anchor is centred.
fn arrow_layer(key: &str, side: Side, t: &BeuiTheme) -> El {
    // (fill path, stroke path, pin) — the box spans 6 points inside the
    // border's inner edge and 6 outside, so the tip reaches 5 past the outer
    // edge (beUI's `tip.depth = border - ARROW_REACH`). The pin hangs one
    // border width in from the box edge, matching that inner-edge reference.
    let reach = ARROW_REACH - 1.0;
    let (fill, stroke, pin): (&str, &str, Pin) = match side {
        Side::Top => (
            "M 0.5 5.5 L 6 12 L 11.5 5.5 L 11.5 3.5 L 0.5 3.5 Z",
            "M 0.5 5.5 L 6 12 L 11.5 5.5",
            // Stretches across the surface's width, bottom-pinned.
            (Some(0.0), None, Some(0.0), Some(-reach)),
        ),
        Side::Bottom => (
            "M 0.5 6.5 L 6 0 L 11.5 6.5 L 11.5 8.5 L 0.5 8.5 Z",
            "M 0.5 6.5 L 6 0 L 11.5 6.5",
            (Some(0.0), Some(-reach), Some(0.0), None),
        ),
        Side::Left => (
            "M 5.5 0.5 L 12 6 L 5.5 11.5 L 3.5 11.5 L 3.5 0.5 Z",
            "M 5.5 0.5 L 12 6 L 5.5 11.5",
            // Stretches down the surface's height, right-pinned.
            (None, Some(0.0), Some(-reach), Some(0.0)),
        ),
        Side::Right => (
            "M 6.5 0.5 L 0 6 L 6.5 11.5 L 8.5 11.5 L 8.5 0.5 Z",
            "M 6.5 0.5 L 0 6 L 6.5 11.5",
            (Some(-reach), Some(0.0), None, Some(0.0)),
        ),
    };
    // beUI paints the fill with the surface's own background and strokes the
    // border colour (the blended border-over-background is deferred).
    el().key(key)
        .a11y_hidden()
        .pin(pin.0, pin.1, pin.2, pin.3)
        .center()
        .child(
            canvas(Shape::new().fill_svg(fill, t.bg).stroke_svg(
                stroke,
                1.0,
                LineCap::Butt,
                t.card_border,
            ))
            .size(ARROW_SIZE, ARROW_SIZE),
        )
}

#[cfg(test)]
mod tests;
