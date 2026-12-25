//! The beUI `Tilt Card` (beui.dev's motion/tilt-card): a card that tilts in
//! 3D toward the cursor with a cursor-tracked glare, disabled on touch and
//! for reduced motion, ported from React + Motion to Rune element builders.
//!
//! beUI tracks the pointer with two motion values — `ry = (px − 0.5) × max`
//! and `rx = (0.5 − py) × max` in degrees, fed through `useSpring(_, SPRING_MOUSE)`
//! — and composes `perspective(1000px) rotateX(srx) rotateY(sry)` on the root.
//! Rune carries the whole follow in its own runtime: the angles ride
//! `El::live_rotate_x` / `El::live_rotate_y` bound to smoothed [`Live`] values
//! (beUI's motion values), whose spring is [`SPRING_MOUSE`] resolved —
//! Rune's smoothed binding is interruptible exactly like `useSpring`'s
//! re-target-on-every-mousemove, and it advances per frame with no poll, no
//! caller clock and no view rebuild (the first port in the collection that
//! needs no `tick` at all). The angles land in radians with beUI's exact
//! signs: Rune's `rotate_x` / `rotate_y` share CSS's convention (positive
//! `rotate_x` tips the top edge away, positive `rotate_y` turns the right
//! edge away), so the card leans "into" the screen under the pointer the way
//! beUI's transform does, with `El::perspective` at beUI's 1000 px default.
//!
//! The glare — beUI's `radial-gradient(circle at gx% gy%, var(--foreground),
//! transparent 50%)` layer at 15 % opacity — repaints as a soft foreground
//! disc whose centre rides `El::live_offset` straight to the pointer (beUI
//! sets `gx`/`gy` with no spring, so the disc lands instantly), clipped to
//! the card's rounded corners by the root's `clip_rounded`. Rune's gradient
//! centre is a build-time geometry, so the disc carries a centred
//! [`El::radial_gradient`] and moves whole: the glow fades out a quarter of
//! the disc's side from the pointer, matching beUI's farthest-corner fade at
//! the demo's card size; the disc's side is the [`TiltState::glare_extent`]
//! knob. The disc is laid at the card's origin, and the layout lane seeds its
//! offset so the at-rest glare sits at the card's centre — beUI's
//! `gx = gy = 50 %` before the first move — until the first pointer move
//! hands it the pointer.
//!
//! beUI's guards port verbatim: touch-originated moves are skipped per event
//! (`PointerEvent::touch()` — beUI's `useHoverCapable`, which also disables
//! the phantom hover a finger leaves behind), and the `reduce_motion` knob
//! freezes the tilt and drops the glare outright (beUI's `useReducedMotion`
//! branch). Leaving the card springs the tilt back flat (beUI's `onMouseLeave`
//! resets `rx`/`ry` only — the glare stays where the pointer left it, verbatim).
//!
//! Deferred with notes: `transformStyle: preserve-3d` has no knob to port —
//! Rune composites the whole tilted subtree into its perspective layer, so
//! flat content reads identically; beUI's `useHoverCapable` also checks the
//! `(pointer: fine)` media query, which a headless Rune build cannot query —
//! the per-event touch guard carries the same read on real devices.

use std::sync::{Arc, Mutex, PoisonError};

use rune::{El, Live, Tx, el};

use crate::motion::SPRING_MOUSE;
use crate::theme::BeuiTheme;

/// The caller-owned state behind [`tilt_card`] (the marquee's
/// caller-owned-state shape): the live bindings the card's layers read, plus
/// the build-time knobs the caller tunes.
pub struct TiltState {
    /// The rotateX target in radians (beUI's `rx` motion value). Bound
    /// through [`SPRING_MOUSE`] — set it from anywhere and the presented
    /// tilt follows the interruptible spring.
    pub rx: Live<f32>,
    /// The rotateY target in radians (beUI's `ry` motion value).
    pub ry: Live<f32>,
    /// The glare disc's offset from its laid-out position (beUI's `gx`/`gy`
    /// pair, which ride with no spring of their own).
    pub glare_offset: Live<[f32; 2]>,
    /// Tilt range edge to edge, in degrees, so each edge leans half of it
    /// (beUI's `max`). Default: 12.
    max: f32,
    /// Whether the glare mounts (beUI's `glare`). Default: true.
    glare: bool,
    /// The card's corner radius — beUI's `rounded-2xl`, which the glare
    /// clips to. Default: 16 pt.
    radius: f32,
    /// The glare disc's side in points; the glow fades out a quarter of it
    /// from the pointer. Default: 400 pt (a quarter-turn of it reads like
    /// beUI's farthest-corner fade on the demo's 280 pt card).
    glare_extent: f32,
    /// Freeze the tilt and drop the glare (beUI's `useReducedMotion` branch).
    reduce_motion: bool,
    key: String,
    shared: Arc<Mutex<TiltShared>>,
}

#[derive(Default)]
struct TiltShared {
    /// Whether the pointer has moved over the card at least once: until it
    /// has, the layout lane keeps the glare seeded at the card's centre
    /// (beUI's `gx = gy = 50 %`); after, the pointer owns the offset.
    moved: bool,
}

impl TiltState {
    /// A resting state: flat card, glare parked at centre once layout runs.
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            rx: Live::new(0.0),
            ry: Live::new(0.0),
            glare_offset: Live::new([0.0, 0.0]),
            max: 12.0,
            glare: true,
            radius: 16.0,
            glare_extent: 400.0,
            reduce_motion: false,
            key: key.into(),
            shared: Arc::new(Mutex::new(TiltShared::default())),
        }
    }

    /// Tilt range edge to edge, in degrees, so each edge leans half of it
    /// (beUI's `max`). Default: 12.
    pub fn max(mut self, deg: f32) -> Self {
        self.max = if deg.is_finite() { deg } else { 12.0 };
        self
    }

    /// Shows a soft highlight that follows the pointer (beUI's `glare`).
    /// Default: true.
    pub fn glare(mut self, yes: bool) -> Self {
        self.glare = yes;
        self
    }

    /// The card's corner radius — beUI's `rounded-2xl`, which the glare
    /// clips to. Default: 16 pt.
    pub fn radius(mut self, pt: f32) -> Self {
        self.radius = if pt.is_finite() && pt > 0.0 { pt } else { 16.0 };
        self
    }

    /// The glare disc's side in points; the glow fades out a quarter of it
    /// from the pointer. Default: 400 pt.
    pub fn glare_extent(mut self, pt: f32) -> Self {
        self.glare_extent = if pt.is_finite() && pt > 0.0 {
            pt
        } else {
            400.0
        };
        self
    }

    /// Freeze the tilt and drop the glare (beUI's `useReducedMotion`
    /// branch). Default: false.
    pub fn reduce_motion(mut self, yes: bool) -> Self {
        self.reduce_motion = yes;
        self
    }
}

/// beUI's Tilt Card: a clipped, rounded shell that tilts in 3D toward the
/// cursor and carries a cursor-tracked glare over the caller's children. The
/// caller sizes and paints the card (`w`/`h`/`fill` — beUI's `className`).
///
/// ```rust,ignore
/// tilt_card(&s.tilt, col().child(text("Tilt me")), &t).w(280.0).h(200.0)
/// ```
pub fn tilt_card(state: &TiltState, children: El, t: &BeuiTheme) -> El {
    let key = state.key.clone();
    // Each edge leans half the range: beUI's `ry = (px − 0.5) × max` with
    // max in degrees reaches ±max/2 at the edges. Rune takes radians.
    let max_rad = state.max.to_radians() * 0.5;
    let extent = state.glare_extent;
    let half = extent * 0.5;
    let glare_on = state.glare && !state.reduce_motion;
    let enabled = !state.reduce_motion;

    // The live handles the handlers own — 'static clones, the marquee's
    // feedback-lane shape.
    let rx_move = state.rx.clone();
    let ry_move = state.ry.clone();
    let glare_move = state.glare_offset.clone();
    let glare_seed = state.glare_offset.clone();
    let seed_shared = state.shared.clone();
    let move_shared = state.shared.clone();
    let rx_leave = state.rx.clone();
    let ry_leave = state.ry.clone();

    let mut card = el()
        .key(key.clone())
        .radius(state.radius)
        .clip_rounded(state.radius)
        .hit()
        // The tilt: smoothed live bindings, so the presented angles follow
        // SPRING_MOUSE with no caller clock and no view rebuild.
        .live_rotate_x(state.rx.smooth(SPRING_MOUSE))
        .live_rotate_y(state.ry.smooth(SPRING_MOUSE))
        // Layout lane: keep the glare parked at the card's centre until the
        // first pointer move hands it the pointer (beUI's gx = gy = 50 %).
        .on_layout_any(move |rect, tx: &mut Tx| {
            let shared = seed_shared.lock().unwrap_or_else(PoisonError::into_inner);
            if !shared.moved {
                glare_seed.set([rect[2] * 0.5 - half, rect[3] * 0.5 - half]);
            }
            tx.live_only();
        })
        // Leaving springs the tilt back flat; the glare stays where the
        // pointer left it — beUI's onMouseLeave resets rx/ry only.
        .on_hover_change_any(move |hovered, _: &mut Tx| {
            if !hovered {
                rx_leave.set(0.0);
                ry_leave.set(0.0);
            }
        })
        // The pointer lane: beUI's onMouseMove. Touch-originated moves are
        // skipped per event (beUI's useHoverCapable — a finger leaves a
        // phantom hover behind).
        .on_pointer_move_any(move |p, tx: &mut Tx| {
            if !enabled || p.touch() || p.w <= 0.0 || p.h <= 0.0 {
                return;
            }
            let px = (p.x / p.w).clamp(0.0, 1.0);
            let py = (p.y / p.h).clamp(0.0, 1.0);
            // beUI: ry = (px − 0.5) × max, rx = (0.5 − py) × max — degrees on
            // CSS rotateX/rotateY; Rune's rotate_x/rotate_y share the CSS
            // convention, so the signs carry verbatim into radians.
            rx_move.set((0.5 - py) * max_rad);
            ry_move.set((px - 0.5) * max_rad);
            // The glare has no follow spring (beUI sets gx/gy directly).
            glare_move.set([p.x - half, p.y - half]);
            move_shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .moved = true;
            tx.live_only();
        })
        .child(children);

    if glare_on {
        card = card.child(
            el().key(format!("{key}.glare"))
                .absolute(0.0, 0.0)
                .w(extent)
                .h(extent)
                .live_offset(&state.glare_offset)
                .radial_gradient(
                    [0.5, 0.5],
                    half,
                    [
                        (0.0, t.text.alpha(0.15)),
                        (0.5, t.text.alpha(0.0)),
                        (1.0, t.text.alpha(0.0)),
                    ],
                )
                .inert()
                .a11y_hidden(),
        );
    }

    card
}
