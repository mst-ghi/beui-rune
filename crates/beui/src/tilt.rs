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

    /// Park the card mid-tilt without a pointer event — snapshot scenes and
    /// tests seed a pose this way: the live targets set directly (a fresh
    /// mount lands at its authored value at once, so the card mounts at the
    /// seeded angles) and the glare parked on a virtual pointer. Marks the
    /// pointer as having moved, so the layout lane stops re-seeding the
    /// glare centre.
    pub fn pose(&self, rx_rad: f32, ry_rad: f32, glare: [f32; 2]) {
        self.rx.set(rx_rad);
        self.ry.set(ry_rad);
        self.glare_offset.set(glare);
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .moved = true;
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

#[cfg(test)]
mod tests {
    use super::*;

    use rune::{Color, Cx, Env, Runtime, TextStyle, col, text};

    use crate::theme::theme;

    struct S {
        tilt: TiltState,
    }

    /// The demo's card content: eyebrow, title, description.
    fn content() -> El {
        col()
            .gap(6.0)
            .child(
                text("Premium")
                    .font(TextStyle::new(12.0, 500.0))
                    .color(Color::srgba(0x737373FF)),
            )
            .child(text("Tilt me").font(TextStyle::new(24.0, 500.0)))
            .child(
                text("Move your cursor across the card to see 3D tilt + glare.")
                    .font(TextStyle::new(13.0, 400.0)),
            )
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        // The window is larger than the card so the tests can leave it.
        col().child(
            tilt_card(&s.tilt, content(), &theme(false))
                .w(280.0)
                .h(200.0),
        )
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
    }

    fn drive(rt: &mut Runtime<S>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1.0 / 120.0);
        }
    }

    /// beUI's `rx = (0.5 − py) × max`, in radians with each edge leaning
    /// half the range: pointer at (252, 28) on the 280 × 200 card leans
    /// rotateX by 0.36 × 6° and rotateY by 0.40 × 6°.
    const RX_TARGET: f32 = 0.36 * 6.0_f32.to_radians();
    const RY_TARGET: f32 = 0.40 * 6.0_f32.to_radians();

    #[test]
    fn the_card_rests_flat_with_the_glare_parked_centred() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        let card = rt.presented_pose("card").unwrap();
        assert!(card.rotate_x().abs() < 1e-4, "resting rotate_x");
        assert!(card.rotate_y().abs() < 1e-4, "resting rotate_y");

        // The seed publishes during frame 0's layout — one more frame paints it.
        drive(&mut rt, 2);

        // The layout lane seeded the glare at the card's centre: the disc
        // (laid at the card's origin, 400 × 400) carries the offset
        // (140 − 200, 100 − 200), so its centre lands on (140, 100).
        let glare = info(&rt, "card.glare");
        assert!(
            (glare.rect[0] + 60.0).abs() < 0.5,
            "glare x {:?}",
            glare.rect
        );
        assert!(
            (glare.rect[1] + 100.0).abs() < 0.5,
            "glare y {:?}",
            glare.rect
        );
        assert!((glare.rect[2] - 400.0).abs() < 0.5);
        assert!((glare.rect[3] - 400.0).abs() < 0.5);
    }

    #[test]
    fn the_pointer_tilts_the_card_through_the_mouse_spring() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        rt.pointer_move(252.0, 28.0);
        rt.frame(1.0 / 120.0);

        // The follow is a spring, not an instant landing: mid-flight the
        // angles sit strictly between flat and the target.
        let card = rt.presented_pose("card").unwrap();
        assert!(
            card.rotate_x() > 1e-4 && card.rotate_x() < RX_TARGET,
            "rotate_x mid-spring {}",
            card.rotate_x()
        );
        assert!(
            card.rotate_y() > 1e-4 && card.rotate_y() < RY_TARGET,
            "rotate_y mid-spring {}",
            card.rotate_y()
        );

        // 2 s settles the 0.24 s follow spring onto beUI's exact targets.
        drive(&mut rt, 240);
        let card = rt.presented_pose("card").unwrap();
        assert!(
            (card.rotate_x() - RX_TARGET).abs() < 1e-3,
            "rotate_x settled {}",
            card.rotate_x()
        );
        assert!(
            (card.rotate_y() - RY_TARGET).abs() < 1e-3,
            "rotate_y settled {}",
            card.rotate_y()
        );

        // The glare tracks the pointer: the disc's centre rides (252, 28).
        // The card itself is tilted at the target, so the presented bbox is
        // the perspective-projected one — the centre is exact to a few
        // points, the side foreshortened by the small lean (the glare sits
        // inside the tilt layer, as beUI's does).
        let glare = info(&rt, "card.glare");
        let cx = glare.rect[0] + glare.rect[2] * 0.5;
        let cy = glare.rect[1] + glare.rect[3] * 0.5;
        assert!((cx - 252.0).abs() < 4.0, "glare centre x {cx}");
        assert!((cy - 28.0).abs() < 4.0, "glare centre y {cy}");
    }

    #[test]
    fn leaving_springs_the_card_flat_and_the_glare_stays_put() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 240);
        let settled = rt.presented_pose("card").unwrap();
        assert!((settled.rotate_x() - RX_TARGET).abs() < 1e-3);
        assert!((settled.rotate_y() - RY_TARGET).abs() < 1e-3);

        // Pointer leaves the card (still inside the window): beUI's
        // onMouseLeave resets rx/ry, and the springs carry it back flat.
        rt.pointer_move(320.0, 240.0);
        rt.frame(1.0 / 120.0);
        let leaving = rt.presented_pose("card").unwrap();
        assert!(leaving.rotate_x() < RX_TARGET - 1e-4, "rotate_x returning");
        assert!(leaving.rotate_y() < RY_TARGET - 1e-4, "rotate_y returning");
        drive(&mut rt, 240);
        let flat = rt.presented_pose("card").unwrap();
        assert!(
            flat.rotate_x().abs() < 1e-3,
            "rotate_x flat {}",
            flat.rotate_x()
        );
        assert!(
            flat.rotate_y().abs() < 1e-3,
            "rotate_y flat {}",
            flat.rotate_y()
        );

        // The glare is frozen at the last pointer position — beUI resets
        // rx/ry only, verbatim.
        let glare = info(&rt, "card.glare");
        assert!(
            (glare.rect[0] - 52.0).abs() < 0.5,
            "glare x frozen {:?}",
            glare.rect
        );
        assert!(
            (glare.rect[1] + 172.0).abs() < 0.5,
            "glare y frozen {:?}",
            glare.rect
        );
    }

    #[test]
    fn the_max_knob_scales_the_lean() {
        let s = S {
            tilt: TiltState::new("card").max(24.0),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 240);
        let card = rt.presented_pose("card").unwrap();
        // max 24 doubles both leans.
        assert!(
            (card.rotate_x() - 2.0 * RX_TARGET).abs() < 2e-3,
            "rotate_x {}",
            card.rotate_x()
        );
        assert!(
            (card.rotate_y() - 2.0 * RY_TARGET).abs() < 2e-3,
            "rotate_y {}",
            card.rotate_y()
        );
    }

    #[test]
    fn reduce_motion_freezes_the_tilt_and_drops_the_glare() {
        let s = S {
            tilt: TiltState::new("card").reduce_motion(true),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        assert!(
            rt.elements()
                .into_iter()
                .all(|e| e.key.as_deref() != Some("card.glare")),
            "reduced motion drops the glare"
        );

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 60);
        let card = rt.presented_pose("card").unwrap();
        assert!(
            card.rotate_x().abs() < 1e-4,
            "tilt frozen {}",
            card.rotate_x()
        );
        assert!(
            card.rotate_y().abs() < 1e-4,
            "tilt frozen {}",
            card.rotate_y()
        );
    }

    #[test]
    fn glare_off_keeps_the_tilt_but_drops_the_disc() {
        let s = S {
            tilt: TiltState::new("card").glare(false),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        assert!(
            rt.elements()
                .into_iter()
                .all(|e| e.key.as_deref() != Some("card.glare")),
            "glare(false) drops the disc"
        );

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 240);
        let card = rt.presented_pose("card").unwrap();
        assert!((card.rotate_x() - RX_TARGET).abs() < 1e-3);
        assert!((card.rotate_y() - RY_TARGET).abs() < 1e-3);
    }

    #[test]
    fn pose_parks_the_card_mid_tilt_without_a_pointer_event() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let (rx, ry) = (0.28 * 6.0_f32.to_radians(), 0.30 * 6.0_f32.to_radians());
        s.tilt.pose(rx, ry, [24.0, -158.0]);
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        // A fresh mount lands at the seeded angles at once.
        let card = rt.presented_pose("card").unwrap();
        assert!(
            (card.rotate_x() - rx).abs() < 1e-3,
            "mounted at rx {}",
            card.rotate_x()
        );
        assert!(
            (card.rotate_y() - ry).abs() < 1e-3,
            "mounted at ry {}",
            card.rotate_y()
        );

        // The layout lane does not re-seed the glare: it stays parked on
        // the virtual pointer (the card's lean foreshortens the presented
        // bbox, so the centre carries the few-point perspective slack).
        drive(&mut rt, 4);
        let glare = info(&rt, "card.glare");
        let cx = glare.rect[0] + glare.rect[2] * 0.5;
        let cy = glare.rect[1] + glare.rect[3] * 0.5;
        assert!((cx - 224.0).abs() < 4.0, "glare centre x {cx}");
        assert!((cy - 42.0).abs() < 4.0, "glare centre y {cy}");
    }
}
