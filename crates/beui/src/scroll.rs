//! The beUI `Scroll Animation` kit (beui.dev's components/motion/
//! scroll-animation — five pieces: Smooth Scroll, Scroll Progress, Parallax
//! Scroll, Scroll To Button and Scroll Reveal), ported from React + Motion +
//! Lenis to Rune's native scroll pipeline.
//!
//! beUI's kit is built around a virtual-scroll provider: `<SmoothScroll>`
//! wraps the page (or a contained box, `root={false}`) in Lenis, a
//! `useSmoothScroll()` hook publishes the page's `scrollY` / `progress` /
//! `velocity` motion values plus a programmatic `scrollTo`, and the other
//! four pieces are consumers — a reading-progress bar, a drifting parallax
//! wrapper, a scroll-to button and an in-view reveal. Rune folds almost all
//! of that into its scroll viewport, the same fold the timeline port rode:
//! wheel easing, touch momentum, drag, elastic edges and settle-on-event are
//! the viewport's own physics (no Lenis, no lerp knob), `El::on_scroll_offset`
//! reports the offset per frame in the frame that draws it, and
//! `Tx::scroll_to` / `Tx::scroll_to_with` glide programmatically.
//!
//! So the port splits beUI's provider into a caller-owned [`ScrollState`]
//! store plus one [`scroll_area`] viewport that feeds it: the store carries
//! the three published values as [`Live`] lanes (offset, progress 0..1,
//! velocity — the lives must outlive a single build, the marquee's
//! `MarqueeState` shape) and the area installs the offset reporter. The
//! consumers take the same store: [`scroll_progress_bar`] rides the progress
//! lane on beUI's soft scroll spring, [`parallax`] children self-report their
//! window-space geometry every scroll frame and ride the drift on the same
//! spring, [`scroll_to`] pushes glide requests through `Tx`, and
//! [`scroll_reveal`] swaps its lane targets on a native
//! `IntersectionObserver` report — the `useInView` analog Rune already ships.
//!
//! The mapping carries beUI's numbers verbatim where lanes exist: the progress
//! bar's 2 pt height and `bg-primary` fill, the parallax drift
//! `speed × 100` px mapped `travel → −travel` across the element's viewport
//! transit (beUI's `useScroll` `offset: ["start end", "end start"]` restated
//! in window points), the reveal's 16 px rise / 8 px blur / 0.6 s ease-out /
//! 0.3 threshold defaults, and the shared soft follow — scroll-progress.tsx's
//! `PROGRESS_SPRING` and parallax.tsx's `PARALLAX_SPRING` are the same
//! constant (stiffness 120 / damping 30 / mass 0.6), resolved once as
//! [`SPRING_SCROLL`](`crate::motion::SPRING_SCROLL`).
//!
//! Deferred with notes: the Lenis smoothing knobs (`lerp`, `duration`,
//! `wheelMultiplier`, `touch`) have no lane — Rune's viewport carries its own
//! wheel and touch physics, and mouse drag-to-scroll opts in via the area's
//! [`ScrollArea::mouse_drag`] knob (the timeline's read); the page mode
//! (`root={true}`) is the same builder used as the page's root viewport — any
//! [`scroll_area`] can be the window-sized top box, and a second area can
//! feed the same store; beUI's provider-less `useSmoothScroll` fallback
//! (a native window listener) has no analog — lanes rest at their defaults
//! until an area feeds them; the velocity lane is the signed delta per
//! reported frame (beUI's native-listener path normalizes by real `dt`, Rune's
//! reporter cadence is the frame cadence, and the lane holds its last value
//! when reports stop — a consumer that wants decay smooths toward zero
//! itself); `ScrollTo`'s `duration` knob maps onto the glide's spring as
//! `Spring::new(duration, 0)` (Rune's perceptual spring), and its selector
//! targets land on `Tx::scroll_center_in` — centering has no offset knob, so
//! beUI's clear-the-sticky-header offset maps to [`El::scroll_margin`] on the
//! stuck header itself; `ScrollProgress`'s `fixed` / `position` knobs
//! collapse into caller placement (Rune overlays are explicit — the bar
//! returns unpositioned and the caller puts it where the page puts it); the
//! circle variant is deferred to the Tier 4 vector layer (a growing
//! `stroke-dashoffset` needs a live dash lane, and Rune's `border_dash` is
//! static — the loader port's spinning arcs only turn); and `ScrollReveal`'s
//! `delay` knob has no lane on a [`Live`] binding (Rune's `enter_delay` is a
//! mount-transition hold, and the reveal never remounts) — chain the reveals
//! or reach for the text-reveal port when a staggered entrance is the goal.
//! The reveal's 8 px default blur clamps to Rune's 4 pt Gaussian ceiling at
//! the lane, the same clamp the text-reveal port takes on its 12 px.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use rune::{
    Curve, Easing, El, IntersectionSpec, Live, ScrollPos, ScrollSpec, Spring, Tx, col, el, row,
    text,
};

use crate::button::{ButtonSize, ButtonVariant, colors};
use crate::motion::{SPRING_SCROLL, SPRINGY};
use crate::theme::BeuiTheme;

// ── beUI's constants, verbatim ──────────────────────────────────────────────

/// The bar's thickness (`height = 2` in scroll-progress.tsx).
const BAR_H: f32 = 2.0;
/// The reveal's slide distance (`y = 16` in scroll-reveal.tsx).
const REVEAL_Y: f32 = 16.0;
/// The reveal's enter blur (`blur = 8`; clamped to Rune's 4 pt Gaussian
/// ceiling when the lane builds).
const REVEAL_BLUR: f32 = 8.0;
/// The reveal's duration (`duration = 0.6`).
const REVEAL_DURATION: f32 = 0.6;
/// The reveal's trigger portion (`amount = 0.3`).
const REVEAL_AMOUNT: f32 = 0.3;
/// The parallax drift scale (`speed × 100` px, parallax.tsx's
/// `const travel = speed * 100`).
const PARALLAX_TRAVEL: f32 = 100.0;

// ── the store ───────────────────────────────────────────────────────────────

/// A parallax child's slot in the store: its drift lane, the axis and speed
/// it was mounted with, and the last window-space layout rect its own layout
/// lane reported (the re-solve reads it when the viewport's rect lands).
struct DriftEntry {
    lane: Live<[f32; 2]>,
    axis: ParallaxAxis,
    speed: f32,
    rect: [f32; 4],
}

/// The scroll values and bookkeeping shared with the element handlers (they
/// capture an [`Arc`] clone): the viewport's latest report, the velocity
/// walk and the area's identity.
struct ScrollShared {
    /// The viewport's latest report (beUI's `LenisBridge` payload).
    pos: ScrollPos,
    /// The last reported offset, for the velocity delta.
    last_offset: Option<f32>,
    /// The feeding area's key (`scroll_to` glides it; `None` until an area
    /// mounts — beUI's provider-less read).
    area_key: Option<String>,
    /// The feeding area's axis (beUI's `orientation`).
    axis: ScrollOrientation,
    /// The viewport's laid-out rect in window points, published by the area's
    /// own layout lane (the parallax children read it every scroll frame).
    view_rect: [f32; 4],
    /// A caller-parked progress fraction the area applies once the first
    /// scroll report lands (the tilt pose's snapshot knob; the lanes are
    /// seeded at the park so a fresh mount lands there at once).
    park_progress: Option<f32>,
    /// One drift slot per parallax child, keyed by the child's key (the
    /// builder re-inserts per build; a removed child's slot rests).
    drifts: HashMap<String, DriftEntry>,
}

impl Default for ScrollShared {
    fn default() -> Self {
        ScrollShared {
            pos: ScrollPos::default(),
            last_offset: None,
            area_key: None,
            axis: ScrollOrientation::Vertical,
            view_rect: [0.0; 4],
            park_progress: None,
            drifts: HashMap::new(),
        }
    }
}

/// The smooth-scroll store, owned by the caller and shared with every piece
/// mounted against it (beUI's `SmoothScrollApi` — `scrollY` / `progress` /
/// `velocity` as lanes): one [`scroll_area`] feeds it, and the progress bar,
/// the parallax children and the scroll-to buttons read it. The lives must
/// outlive a single build — a fresh one per rebuild would reset the springs —
/// so own one in your state and hand it to every call.
#[derive(Clone)]
pub struct ScrollState {
    /// The viewport's offset along its scroll axis, in points (beUI's
    /// `scrollY`).
    offset: Live<f32>,
    /// The scroll position as `0..1` of the scrollable range (beUI's
    /// `progress`).
    progress: Live<f32>,
    /// The signed offset delta of the last report, in points per reported
    /// frame (beUI's `velocity`).
    velocity: Live<f32>,
    shared: Arc<Mutex<ScrollShared>>,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollState {
    /// Lanes at rest: offset 0, progress 0, velocity 0, nothing feeding.
    pub fn new() -> ScrollState {
        ScrollState {
            offset: Live::new(0.0),
            progress: Live::new(0.0),
            velocity: Live::new(0.0),
            shared: Arc::new(Mutex::new(ScrollShared::default())),
        }
    }

    /// Parks the box at a progress fraction for its next mount (the tilt
    /// pose's snapshot knob): the progress lane is seeded so a fresh mount
    /// lands there at once — the reading bar renders full or empty from the
    /// first frame — and the area translates the fraction to px off the
    /// first scroll report and glides the box there before the wheel, drag
    /// or glide takes over. A no-op until a [`scroll_area`] mounts against
    /// this store.
    pub fn park_at(&self, progress: f32) {
        let at = progress.clamp(0.0, 1.0);
        self.progress.set(at);
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .park_progress = Some(at);
    }

    /// Reads the viewport's latest report (beUI's hook payload — the offset,
    /// range, viewport and drawn sizes, the direction and the source that
    /// moved it this frame).
    pub fn pos(&self) -> ScrollPos {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pos
    }

    /// Feeds the store from the viewport's report (beUI's `LenisBridge`):
    /// the three lanes take the axis values and the velocity walk takes the
    /// delta. While a [`ScrollState::park_at`] fraction is pending the
    /// report only lands in the mirror — the seeded lanes stand in for the
    /// pre-park read — and the fraction comes back for the area to glide
    /// to. Live-only — feeding never rebuilds.
    fn feed(&self, pos: ScrollPos) -> Option<f32> {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        let (o, m) = match shared.axis {
            ScrollOrientation::Vertical => (pos.offset[1], pos.max[1]),
            ScrollOrientation::Horizontal => (pos.offset[0], pos.max[0]),
        };
        shared.pos = pos;
        if let Some(at) = shared.park_progress {
            // Hold the seeded lanes until the report carries a real range
            // (the mount report can read zero), then hand the fraction to
            // the area for the px translation.
            if m > 0.0 {
                shared.park_progress = None;
                drop(shared);
                return Some(at);
            }
            return None;
        }
        let delta = shared.last_offset.map_or(0.0, |last| o - last);
        shared.last_offset = Some(o);
        drop(shared);
        self.offset.set(o);
        self.progress.set(if m > 0.0 {
            (o / m).clamp(0.0, 1.0)
        } else {
            0.0
        });
        self.velocity.set(delta);
        None
    }

    /// The drift slot for a parallax child, keyed by its key (created once —
    /// the smooth follow must survive rebuilds — and refreshed with the
    /// build's knobs). Returns the lane handle the element binds.
    fn drift(&self, key: &str, axis: ParallaxAxis, speed: f32) -> Live<[f32; 2]> {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = shared
            .drifts
            .entry(key.to_string())
            .or_insert_with(|| DriftEntry {
                lane: Live::new([0.0, 0.0]),
                axis,
                speed,
                rect: [0.0; 4],
            });
        entry.axis = axis;
        entry.speed = speed;
        entry.lane.clone()
    }
}

// ── the area ────────────────────────────────────────────────────────────────

/// Which way a scroll viewport runs (beUI's `orientation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollOrientation {
    /// The viewport scrolls vertically (the default).
    #[default]
    Vertical,
    /// The viewport scrolls horizontally.
    Horizontal,
}

/// The scroll area's knobs: the viewport box the rest of the kit mounts
/// against (beUI's `<SmoothScroll root={false}>` — and the page mode too:
/// size it to the window and it *is* the page's viewport).
#[derive(Clone, Debug)]
pub struct ScrollArea {
    /// The element key prefix (also the glide target for `scroll_to`).
    key: String,
    /// The axis that scrolls (beUI's `orientation`, default vertical).
    orientation: ScrollOrientation,
    /// The box's width in pt (beUI's `w-full max-w-lg` demo box).
    width: f32,
    /// The box's height in pt (beUI's `h-64` demo box).
    height: f32,
    /// Lets a mouse drag pan the viewport like a touch drag (Rune's
    /// `scroll_mouse_drag` — the timeline's opt-in; beUI's `touch` knob
    /// stands in for the smooth-touch read, off by default).
    mouse_drag: bool,
}

impl Default for ScrollArea {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollArea {
    /// beUI's demo box defaults: a 384 × 256 pt vertical viewport.
    pub fn new() -> ScrollArea {
        ScrollArea {
            key: "scroll-area".to_string(),
            orientation: ScrollOrientation::Vertical,
            width: 384.0,
            height: 256.0,
            mouse_drag: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> ScrollArea {
        self.key = key.into();
        self
    }

    /// Sets the axis that scrolls (beUI's `orientation`).
    pub fn orientation(mut self, orientation: ScrollOrientation) -> ScrollArea {
        self.orientation = orientation;
        self
    }

    /// Sets the box's width in pt.
    pub fn width(mut self, pts: f32) -> ScrollArea {
        self.width = pts;
        self
    }

    /// Sets the box's height in pt.
    pub fn height(mut self, pts: f32) -> ScrollArea {
        self.height = pts;
        self
    }

    /// Lets a mouse drag pan the viewport (beUI's `touch` knob's read).
    pub fn mouse_drag(mut self, yes: bool) -> ScrollArea {
        self.mouse_drag = yes;
        self
    }
}

/// Renders a beUI smooth-scroll area: the viewport whose physics carry the
/// wheel, the touch momentum, the drag and the elastic edges (Lenis's job,
/// native here), reporting every offset frame into the caller's
/// [`ScrollState`] — the provider the progress bar, the parallax children and
/// the scroll-to buttons mount against.
///
/// ```rust,ignore
/// struct App { scroll: beui::ScrollState }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     beui::scroll_area(&s.scroll, beui::ScrollArea::new(), my_content())
/// }
/// ```
pub fn scroll_area(state: &ScrollState, cfg: ScrollArea, content: El) -> El {
    let cell = state.shared.clone();
    let axis = cfg.orientation;

    // The store learns who feeds it (beUI's provider identity), so
    // `scroll_to` glides the right viewport and the parallax children read
    // the right box.
    {
        let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
        shared.area_key = Some(cfg.key.clone());
        shared.axis = axis;
    }

    // The viewport is the axis's flex container, so the content sits on the
    // main axis and lays out at its natural size (a plain `el()` would
    // stretch it across).
    let viewport = match axis {
        ScrollOrientation::Vertical => col().key(cfg.key.clone()).w(cfg.width).h(cfg.height),
        ScrollOrientation::Horizontal => row().key(cfg.key.clone()).w(cfg.width).h(cfg.height),
    };
    let viewport = match axis {
        ScrollOrientation::Vertical => viewport.scroll(ScrollSpec::default()),
        ScrollOrientation::Horizontal => viewport.scroll_x(),
    };
    let viewport = if cfg.mouse_drag {
        viewport.scroll_mouse_drag(true)
    } else {
        viewport
    };

    // The mount park: the ends land before the first draw (a frame-1
    // snapshot's read); mid fractions ride the feed park, where the first
    // report's range translates them to px.
    let mount_cell = cell.clone();
    let viewport = viewport.on_mount_any(move |tx: &mut Tx| {
        let at = {
            let mut shared = mount_cell.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(at) = shared.park_progress else {
                return;
            };
            if at >= 0.999 || at <= 0.001 {
                shared.park_progress = None;
            } else {
                return; // the feed park translates mid fractions
            }
            at
        };
        let key = area_key(&mount_cell);
        if at >= 0.999 {
            tx.scroll_to_bottom_instant(key);
        } else {
            tx.scroll_to_y(key, 0.0);
        }
    });

    // The feed: every offset frame lands in the lanes (beUI's `LenisBridge`),
    // and a pending park fraction glides the box to its px once the first
    // report carries the range.
    let feed_state = state.clone();
    let feed_cell = cell.clone();
    let viewport = viewport.on_scroll_offset_handler(
        move |_access: rune::StateAccess<'_>, pos: ScrollPos, tx: &mut Tx| {
            let park = feed_state.feed(pos);
            if let Some(at) = park {
                let axis = shared_axis(&feed_cell);
                let key = area_key(&feed_cell);
                let max = match axis {
                    ScrollOrientation::Vertical => pos.max[1],
                    ScrollOrientation::Horizontal => pos.max[0],
                };
                match axis {
                    ScrollOrientation::Vertical => tx.scroll_to_y(key, at * max),
                    ScrollOrientation::Horizontal => tx.scroll_to_x(key, at * max),
                }
            }
        },
    );

    // The content never shrinks along the scroll axis (Rune's own scroll_x
    // rule: the content lays out at its natural size, or the range collapses
    // and the viewport can't scroll at all).
    let content = content.shrink_by(0.0);

    // The box's own rect, in window points, for the parallax children's
    // transit math (beUI's container ref). The viewport itself doesn't move
    // on its own scroll, so this reports on resize (and on an outer page's
    // scroll, where the window-space box really does move). The publish
    // re-solves every registered drift, so the children's targets converge
    // whichever lane reports first.
    let rect_cell = cell.clone();
    let viewport = viewport.on_layout_any(move |rect, tx: &mut Tx| {
        let mut shared = rect_cell.lock().unwrap_or_else(PoisonError::into_inner);
        shared.view_rect = rect;
        solve_drifts(&mut shared);
        tx.live_only();
    });

    viewport.child(content)
}

// ── the reading progress bar ────────────────────────────────────────────────

/// The progress bar's knobs (beUI's `ScrollProgressBar`): a thin accent bar
/// whose presented width rides the store's progress lane. beUI's `fixed` /
/// `position` knobs collapse into caller placement — Rune overlays are
/// explicit, so the bar returns unpositioned and the caller puts it where the
/// page puts it (`.absolute(0.0, 0.0)` over a shell, or in flow above the
/// area).
#[derive(Clone, Debug)]
pub struct ScrollProgress {
    /// The element key prefix.
    key: String,
    /// Bar thickness in pt (beUI's `height`, default 2).
    height: f32,
    /// Spring-smooth the value on the soft scroll spring (beUI's `spring`;
    /// disabled automatically under reduced motion).
    spring: bool,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: the bar reads the raw lane.
    reduce_motion: bool,
}

impl Default for ScrollProgress {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollProgress {
    /// beUI's defaults: a 2 pt smoothed bar.
    pub fn new() -> ScrollProgress {
        ScrollProgress {
            key: "scroll-progress".to_string(),
            height: BAR_H,
            spring: true,
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> ScrollProgress {
        self.key = key.into();
        self
    }

    /// Sets the bar thickness in pt (beUI's `height`).
    pub fn height(mut self, pts: f32) -> ScrollProgress {
        self.height = pts;
        self
    }

    /// Toggles the soft spring behind the raw lane (beUI's `spring`).
    pub fn spring(mut self, yes: bool) -> ScrollProgress {
        self.spring = yes;
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> ScrollProgress {
        self.reduce_motion = yes;
        self
    }
}

/// Renders a beUI reading-progress bar: a thin accent strip whose presented
/// width rides the store's progress lane on the soft scroll spring — beUI's
/// `scaleX: value` with `origin-left`, restated as Rune's native
/// [`El::live_w_frac`] (the range-slider fill's trick: the caps stay circular
/// by construction and the width lane never reflows the page).
///
/// ```rust,ignore
/// shell.child(beui::scroll_progress_bar(&s.scroll, beui::ScrollProgress::new(), &t).absolute(0.0, 0.0))
/// ```
pub fn scroll_progress_bar(state: &ScrollState, cfg: ScrollProgress, t: &BeuiTheme) -> El {
    let lane = if cfg.spring && !cfg.reduce_motion {
        state.progress.smooth(SPRING_SCROLL)
    } else {
        (&state.progress).into()
    };
    el().key(cfg.key)
        .w_full()
        .h(cfg.height)
        .fill(t.accent)
        .origin(0.0, 0.5)
        .live_w_frac(lane)
}

// ── the parallax wrapper ────────────────────────────────────────────────────

/// Which way a parallax child drifts (beUI's `axis`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParallaxAxis {
    /// Drifts up and down as the page scrolls (the default).
    #[default]
    Y,
    /// Drifts sideways as the page scrolls.
    X,
}

/// A parallax child's knobs (beUI's `Parallax`).
#[derive(Clone, Debug)]
pub struct Parallax {
    /// The element key prefix (also the drift lane's slot in the store).
    key: String,
    /// Drift as a fraction of the element's travel through the viewport
    /// (beUI's `speed` — positive moves with the scroll, negative against
    /// it; ~0.1–0.5 reads best; default 0.3).
    speed: f32,
    /// Drift sideways or up and down (beUI's `axis`, default y).
    axis: ParallaxAxis,
    /// Spring-smooth the drift (beUI's `spring`, default on).
    spring: bool,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: the child sits sharp at rest (beUI's empty `style`).
    reduce_motion: bool,
}

impl Default for Parallax {
    fn default() -> Self {
        Self::new()
    }
}

impl Parallax {
    /// beUI's defaults: a 0.3-speed vertical drift, smoothed.
    pub fn new() -> Parallax {
        Parallax {
            key: "parallax".to_string(),
            speed: 0.3,
            axis: ParallaxAxis::Y,
            spring: true,
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> Parallax {
        self.key = key.into();
        self
    }

    /// Sets the drift fraction (beUI's `speed`; positive with the scroll,
    /// negative against).
    pub fn speed(mut self, speed: f32) -> Parallax {
        self.speed = speed;
        self
    }

    /// Sets the drift axis (beUI's `axis`).
    pub fn axis(mut self, axis: ParallaxAxis) -> Parallax {
        self.axis = axis;
        self
    }

    /// Toggles the soft spring behind the raw drift (beUI's `spring`).
    pub fn spring(mut self, yes: bool) -> Parallax {
        self.spring = yes;
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> Parallax {
        self.reduce_motion = yes;
        self
    }
}

/// The element's transit progress through the viewport, `0..1`, from
/// window-space rects — beUI's `useScroll` `offset: ["start end",
/// "end start"]`: 0 when the element's start meets the viewport's end, 1
/// when its end leaves the viewport's start.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN-safe guard: `!(span > 0.0)` also catches NaN.
fn transit(view: [f32; 4], rect: [f32; 4], axis: ParallaxAxis) -> Option<f32> {
    let (v_edge, v_span, r_edge, r_span) = match axis {
        ParallaxAxis::Y => (view[1], view[3], rect[1], rect[3]),
        ParallaxAxis::X => (view[0], view[2], rect[0], rect[2]),
    };
    if !(v_span > 0.0) || !(r_span > 0.0) {
        return None;
    }
    Some((((v_edge + v_span) - r_edge) / (v_span + r_span)).clamp(0.0, 1.0))
}

/// Reads the feeding area's key (the park glide's target).
fn area_key(cell: &Arc<Mutex<ScrollShared>>) -> String {
    cell.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .area_key
        .clone()
        .unwrap_or_default()
}

/// Reads the feeding area's axis (the park handler's small unlock-then-ask
/// dance keeps the mutex out of the request path).
fn shared_axis(cell: &Arc<Mutex<ScrollShared>>) -> ScrollOrientation {
    cell.lock().unwrap_or_else(PoisonError::into_inner).axis
}

/// Re-solves every drift target from the published viewport rect and each
/// child's stored rect (beUI's `useTransform` at target time on the
/// smoothed lanes). Idempotent — whichever handler lands first, the other
/// converges.
fn solve_drifts(shared: &mut ScrollShared) {
    let view = shared.view_rect;
    for entry in shared.drifts.values() {
        if let Some(p) = transit(view, entry.rect, entry.axis) {
            let drift = entry.speed * PARALLAX_TRAVEL * (1.0 - 2.0 * p);
            entry.lane.set(match entry.axis {
                ParallaxAxis::Y => [0.0, drift],
                ParallaxAxis::X => [drift, 0.0],
            });
        }
    }
}

/// Wraps a child in a beUI parallax drift: the element's own transit through
/// the feeding viewport maps to a symmetric drift (`travel → −travel`, travel
/// = `speed × 100` px) that rides the soft scroll spring, and the drift's
/// target re-solves every scroll frame from the element's own window-space
/// layout rect (Rune's layout lane — the element measures itself, beUI's
/// `useScroll` target read). The drift is an [`El::live_offset`] lane, so it
/// never reflows the content and never feeds back into its own measure.
///
/// ```rust,ignore
/// beui::parallax(&s.scroll, beui::Parallax::new().speed(-0.6), image())
/// ```
pub fn parallax(state: &ScrollState, cfg: Parallax, child: El) -> El {
    let cell = state.shared.clone();
    let lane = state.drift(&cfg.key, cfg.axis, cfg.speed);
    let key = cfg.key.clone();

    let mut wrap = el().key(key.clone()).child(child);
    if cfg.reduce_motion {
        // beUI's empty `style` — the child sits sharp at rest.
        return wrap;
    }
    wrap = if cfg.spring {
        wrap.live_offset(lane.smooth(SPRING_SCROLL))
    } else {
        wrap.live_offset(&lane)
    };

    // The self-measure: every scroll frame the element's layout rect moves,
    // the rect feeds the slot and every drift re-solves from the viewport's
    // published rect (beUI's useScroll target read, as a layout lane).
    wrap.on_layout_any(move |rect, tx: &mut Tx| {
        let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = shared.drifts.get_mut(&key) {
            entry.rect = rect;
        }
        solve_drifts(&mut shared);
        tx.live_only();
    })
}

// ── the scroll-to button ────────────────────────────────────────────────────

/// Where a scroll-to button glides to (beUI's `ScrollTarget`: a px offset, a
/// selector string or an element — Rune collapses the two element forms into
/// the child's key).
#[derive(Clone, Debug, PartialEq)]
pub enum ScrollTarget {
    /// A px offset along the feeding viewport's scroll axis (beUI's number
    /// target; clamped to the content by the glide itself).
    Px(f32),
    /// A keyed child to reveal and centre (beUI's selector / element
    /// target). beUI's sticky-header offset maps to [`El::scroll_margin`] on
    /// the stuck header — centering has no offset knob.
    Key(String),
}

/// A scroll-to button's knobs (beUI's `ScrollToProps` over the collection's
/// button look).
#[derive(Clone, Debug)]
pub struct ScrollTo {
    /// The element key prefix.
    key: String,
    /// Where to scroll (beUI's `to`).
    target: ScrollTarget,
    /// Extra px offset from the target (beUI's `offset` — px targets only).
    offset: f32,
    /// Overrides the ease duration in seconds (beUI's `duration`), resolved
    /// onto the glide's spring as `Spring::new(duration, 0)` — Rune's
    /// perceptual spring. Key targets ride the default glide and skip this.
    duration: Option<f32>,
    /// The button's visual weight (beUI's demo styles per use; the port
    /// defaults to the ghost variant).
    variant: ButtonVariant,
    /// The button's physical size.
    size: ButtonSize,
    /// Disables interaction and mutes the fill (beUI's `disabled`).
    disabled: bool,
    /// beUI's reduced-motion read (`useSmoothScroll`'s `useReducedMotion`):
    /// the glide jumps instantly (Rune's glide jumps under the system flag
    /// too — this knob carries the caller-wired read).
    reduce_motion: bool,
}

impl Default for ScrollTo {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollTo {
    /// beUI's defaults: a ghost button gliding to the top, no override.
    pub fn new() -> ScrollTo {
        ScrollTo {
            key: "scroll-to".to_string(),
            target: ScrollTarget::Px(0.0),
            offset: 0.0,
            duration: None,
            variant: ButtonVariant::Ghost,
            size: ButtonSize::Small,
            disabled: false,
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> ScrollTo {
        self.key = key.into();
        self
    }

    /// Sets where to scroll (beUI's `to`).
    pub fn target(mut self, target: ScrollTarget) -> ScrollTo {
        self.target = target;
        self
    }

    /// Sets the extra px offset from the target (beUI's `offset`).
    pub fn offset(mut self, pts: f32) -> ScrollTo {
        self.offset = pts;
        self
    }

    /// Overrides the ease duration in seconds (beUI's `duration`).
    pub fn duration(mut self, seconds: f32) -> ScrollTo {
        self.duration = Some(seconds);
        self
    }

    /// Sets the visual weight.
    pub fn variant(mut self, variant: ButtonVariant) -> ScrollTo {
        self.variant = variant;
        self
    }

    /// Sets the physical size.
    pub fn size(mut self, size: ButtonSize) -> ScrollTo {
        self.size = size;
        self
    }

    /// Disables interaction and mutes the fill.
    pub fn disabled(mut self, yes: bool) -> ScrollTo {
        self.disabled = yes;
        self
    }

    /// beUI's reduced-motion read. Wire the system flag from your shell.
    pub fn reduce_motion(mut self, yes: bool) -> ScrollTo {
        self.reduce_motion = yes;
        self
    }
}

/// Renders a beUI scroll-to button: a themed button whose press glides the
/// feeding viewport to the target (beUI's `onClick: scrollTo(to, options)` —
/// the request rides `Tx::scroll_to` / `Tx::scroll_to_with`, clamped to the
/// content by the glide itself, and jumps under reduced motion). The value
/// lives with the store: the button reads the feeding area's identity from
/// it, exactly like `useSmoothScroll()` inside the provider.
///
/// ```rust,ignore
/// beui::scroll_to(&s.scroll, beui::ScrollTo::new().target(beui::ScrollTarget::Key("sec-intro".into())), "Intro", &t)
/// ```
pub fn scroll_to<S: 'static>(state: &ScrollState, cfg: ScrollTo, label: &str, t: &BeuiTheme) -> El {
    let cell = state.shared.clone();
    let (w, h) = cfg.size.dims();
    let (fill, hover, press, label_color) = colors(cfg.variant, cfg.disabled, t);
    let target = cfg.target.clone();
    let offset = cfg.offset;
    let duration = cfg.duration;
    let reduce = cfg.reduce_motion;

    let b = el()
        .key(cfg.key)
        .role("button")
        .label(label)
        .focusable(!cfg.disabled)
        .size(w, h)
        .radius(h / 2.0)
        .center()
        .fill(fill)
        .child(text(label).color(label_color));
    if cfg.disabled {
        return b;
    }
    b.motion(SPRINGY)
        .hover_fill(hover)
        .press_fill(press)
        .on_press(move |_: &mut S, tx: &mut Tx| {
            let (area, axis) = {
                let shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
                (shared.area_key.clone(), shared.axis)
            };
            let Some(area) = area else {
                // beUI's provider-less fallback listens to the window; the
                // port's store has no viewport to glide — the request rests.
                return;
            };
            match target.clone() {
                ScrollTarget::Px(v) => {
                    let at = v + offset;
                    match (axis, reduce) {
                        (ScrollOrientation::Vertical, true) => tx.scroll_to_y(&area, at),
                        (ScrollOrientation::Horizontal, true) => tx.scroll_to_x(&area, at),
                        (ScrollOrientation::Vertical, false) => match duration {
                            Some(secs) => tx.scroll_to_with(&area, 0.0, at, Spring::new(secs, 0.0)),
                            None => tx.scroll_to(&area, 0.0, at),
                        },
                        (ScrollOrientation::Horizontal, false) => match duration {
                            Some(secs) => tx.scroll_to_with(&area, at, 0.0, Spring::new(secs, 0.0)),
                            None => tx.scroll_to(&area, at, 0.0),
                        },
                    }
                }
                ScrollTarget::Key(key) => tx.scroll_center_in(&area, key),
            }
        })
}

// ── the reveal wrapper ──────────────────────────────────────────────────────

/// How much of the element must be visible to trigger the reveal (beUI's
/// `amount: "some" | "all" | number`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RevealAmount {
    /// Any part entering the viewport triggers (Motion's `"some"`).
    Some,
    /// The whole element must be visible (Motion's `"all"`).
    All,
    /// The visible fraction that triggers (beUI's number form).
    Ratio(f32),
}

impl Default for RevealAmount {
    fn default() -> Self {
        RevealAmount::Ratio(REVEAL_AMOUNT)
    }
}

impl RevealAmount {
    /// The observer threshold the amount resolves to.
    fn threshold(self) -> f32 {
        match self {
            RevealAmount::Some => 0.0,
            RevealAmount::All => 1.0,
            RevealAmount::Ratio(r) => r.clamp(0.0, 1.0),
        }
    }
}

/// The reveal's in-view bookkeeping shared with the intersection handler:
/// the current read and whether a `once` reveal has latched.
#[derive(Debug, Default)]
struct RevealShared {
    /// The element's current in-view read (beUI's `inView`).
    in_view: bool,
    /// Whether a `once` reveal has fired (beUI's `once` latch).
    revealed: bool,
    /// The state the lanes were last published against, so a publish only
    /// happens on a flip.
    published: bool,
}

/// The reveal's motion lanes, owned by the caller and shared with the
/// intersection handler: the rise, the fade and the blur — three lives that
/// outlive a single build (the marquee's `MarqueeState` shape). Own one in
/// your state per reveal and hand it to every [`scroll_reveal`] call.
#[derive(Clone)]
pub struct ScrollRevealState {
    /// The rise offset ([`El::live_offset`]).
    offset: Live<[f32; 2]>,
    /// The fade ([`El::live_opacity`]) — the nested element's lane, never the
    /// observed wrapper's (an opacity-0 element reports non-intersecting).
    opacity: Live<f32>,
    /// The blur sigma in pt (beUI's px `filter: blur()`, clamped to Rune's
    /// 4 pt Gaussian ceiling) — [`El::live_blur`].
    blur: Live<f32>,
    shared: Arc<Mutex<RevealShared>>,
}

impl Default for ScrollRevealState {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollRevealState {
    /// Parks the reveal's in-view state for its next mount (the tilt pose's
    /// snapshot knob): the first build reads the parked state and publishes
    /// its lane targets, so a fresh mount lands shown — or hidden — at once,
    /// and a `once` reveal stays latched. The element's own observer owns
    /// the state from there.
    pub fn park(&self, shown: bool) {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        shared.in_view = shown;
        shared.revealed = shown;
        shared.published = shown;
    }

    /// Lanes at their hidden rest (the first build publishes beUI's full
    /// hidden state before the first frame binds).
    pub fn new() -> ScrollRevealState {
        ScrollRevealState {
            offset: Live::new([0.0, 0.0]),
            opacity: Live::new(1.0),
            blur: Live::new(0.0),
            shared: Arc::new(Mutex::new(RevealShared::default())),
        }
    }
}

/// The reveal wrapper's knobs (beUI's `ScrollRevealProps`).
#[derive(Clone, Debug)]
pub struct ScrollReveal {
    /// The element key prefix.
    key: String,
    /// Slide distance in pt before the reveal (beUI's `y`, default 16).
    y: f32,
    /// Enter blur in px (beUI's `blur`, default 8; clamped to Rune's 4 pt
    /// Gaussian ceiling — the text-reveal port's clamp).
    blur: f32,
    /// Reveal duration in seconds (beUI's `duration`, default 0.6).
    duration: f32,
    /// Reveal only once (the default) or every time it enters view (beUI's
    /// `once`).
    once: bool,
    /// The visible portion that triggers (beUI's `amount`, default 0.3).
    amount: RevealAmount,
    /// Scroll root for contained scroll areas (beUI's `root` — the feeding
    /// area's key); the window viewport when `None`.
    root: Option<String>,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: the hidden rest states the resting offset and blur (beUI's
    /// `{ opacity: 0, y: 0, filter: "blur(0px)" }`), the flip lands at once.
    reduce_motion: bool,
}

impl Default for ScrollReveal {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollReveal {
    /// beUI's defaults: 16 pt / 8 px / 0.6 s, once, at 30 %.
    pub fn new() -> ScrollReveal {
        ScrollReveal {
            key: "scroll-reveal".to_string(),
            y: REVEAL_Y,
            blur: REVEAL_BLUR,
            duration: REVEAL_DURATION,
            once: true,
            amount: RevealAmount::default(),
            root: None,
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> ScrollReveal {
        self.key = key.into();
        self
    }

    /// Sets the slide distance in pt (beUI's `y`).
    pub fn y(mut self, pts: f32) -> ScrollReveal {
        self.y = pts;
        self
    }

    /// Sets the enter blur in px (beUI's `blur`).
    pub fn blur(mut self, px: f32) -> ScrollReveal {
        self.blur = px;
        self
    }

    /// Sets the reveal duration in seconds (beUI's `duration`).
    pub fn duration(mut self, seconds: f32) -> ScrollReveal {
        self.duration = seconds;
        self
    }

    /// Toggles re-revealing on every entry (beUI's `once`).
    pub fn once(mut self, yes: bool) -> ScrollReveal {
        self.once = yes;
        self
    }

    /// Sets the visible portion that triggers (beUI's `amount`).
    pub fn amount(mut self, amount: RevealAmount) -> ScrollReveal {
        self.amount = amount;
        self
    }

    /// Names the scroll root for contained areas (beUI's `root`).
    pub fn root(mut self, key: impl Into<String>) -> ScrollReveal {
        self.root = Some(key.into());
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> ScrollReveal {
        self.reduce_motion = yes;
        self
    }
}

/// Publishes the lane targets for a reveal state (beUI's `hidden` / `shown`
/// pair): shown rides the rest, hidden carries the rise and the blur — at
/// zero both under reduced motion, beUI's stated resting offset. The fade is
/// the nested element's lane (see the builder for why it can't live beside
/// the observer).
fn publish_reveal(state: &ScrollRevealState, shown: bool, cfg: &ScrollReveal) {
    if shown {
        state.opacity.set(1.0);
        state.offset.set([0.0, 0.0]);
        state.blur.set(0.0);
    } else if cfg.reduce_motion {
        state.opacity.set(0.0);
        state.offset.set([0.0, 0.0]);
        state.blur.set(0.0);
    } else {
        state.opacity.set(0.0);
        state.offset.set([0.0, cfg.y]);
        state.blur.set(cfg.blur);
    }
}

/// The reveal's ease-out tween (beUI's `transition: { duration, ease:
/// EASE_OUT }` — one curve for the rise, the fade and the blur, all three
/// flipping together).
fn reveal_curve(duration: f32) -> Curve {
    Curve::tween(duration, Easing::EASE_OUT)
}

/// Wraps a child in a beUI scroll reveal: the wrapper observes itself with a
/// native `IntersectionObserver` (Rune's [`El::on_intersection`] — the
/// `useInView` analog), and the in-view flip re-targets the rise, fade and
/// blur lanes on beUI's ease-out tween. The child stays mounted the whole
/// time (beUI's `animate`, not an unmount), and a `once` reveal latches in
/// the store so scrolling away never re-hides it.
///
/// ```rust,ignore
/// beui::scroll_reveal(&s.reveal, beui::ScrollReveal::new().root("feed"), card())
/// ```
pub fn scroll_reveal(state: &ScrollRevealState, cfg: ScrollReveal, child: El) -> El {
    let cell = state.shared.clone();

    // The build-time read: a rebuild re-publishes the current state so an
    // unrelated rebuild never resets a revealed element (the lanes take
    // their targets fresh, idempotent for settled ones).
    let shown = {
        let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = if cfg.once {
            shared.revealed
        } else {
            shared.in_view
        };
        shared.published = shown;
        shown
    };
    publish_reveal(state, shown, &cfg);

    let mut spec = IntersectionSpec::new().threshold(cfg.amount.threshold());
    if let Some(root) = &cfg.root {
        spec = spec.root(root.clone());
    }

    // The flip: a threshold crossing re-publishes the lanes (live-only — the
    // reveal never rebuilds, React's `animate` flip as three retargets). The
    // fade rides a nested element, not the observed wrapper: an element at
    // effective opacity 0 reports non-intersecting, so a wrapper carrying its
    // own fade could never see itself enter (the observer would gate on the
    // very state the reveal is supposed to change). The wrapper stays opaque
    // — the geometry is what the observer reads, beUI's `useInView` — and the
    // child carries the fade, the text-reveal port's blur-lane split.
    let key = cfg.key.clone();
    let flip_cell = cell;
    let flip_state = state.clone();
    let flip_cfg = cfg.clone();
    let once = cfg.once;
    let curve = reveal_curve(cfg.duration);
    let fade_key = format!("{key}.fade");
    let inner = if cfg.reduce_motion {
        el().key(fade_key)
            .w_full()
            .live_opacity(&state.opacity)
            .child(child)
    } else {
        el().key(fade_key)
            .w_full()
            .live_opacity(state.opacity.smooth_with(curve))
            .child(child)
    };
    let wrap = el().key(key).w_full().child(inner);
    if cfg.reduce_motion {
        wrap.live_offset(&state.offset).live_blur(&state.blur)
    } else {
        wrap.live_offset(state.offset.smooth_with(curve))
            .live_blur(state.blur.smooth_with(curve))
    }
    .on_intersection_any(spec, move |entry, tx: &mut Tx| {
        let mut shared = flip_cell.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = if once {
            if entry.is_intersecting {
                shared.revealed = true;
            }
            shared.revealed
        } else {
            shared.in_view = entry.is_intersecting;
            shared.in_view
        };
        if shown != shared.published {
            shared.published = shown;
            drop(shared);
            publish_reveal(&flip_state, shown, &flip_cfg);
        }
        tx.live_only();
    })
}

#[cfg(test)]
mod tests {
    use rune::{Color, Cx, Env, Runtime, Spring as TestSpring, TxHandler, col, row};

    use super::*;
    use crate::theme::theme;

    const BOX_W: f32 = 300.0;
    const BOX_H: f32 = 220.0;
    const SECTION_H: f32 = 80.0;
    const STAGE_H: f32 = 60.0;
    /// Content total: 11 sections, the stage and the three reveal rows.
    const CONTENT_H: f32 = 14.0 * SECTION_H + STAGE_H;
    /// The glide targets the tests drive (both keep the stage in view).
    const SCROLL_ONE: f32 = 100.0;
    const SCROLL_TWO: f32 = 200.0;

    #[derive(Default)]
    struct S {
        scroll: ScrollState,
        reveal_once: ScrollRevealState,
        reveal_every: ScrollRevealState,
        reveal_reduce: ScrollRevealState,
    }

    fn section(i: usize) -> El {
        el().key(format!("sec-{i}"))
            .w_full()
            .h(SECTION_H)
            .fill(Color::srgb_u8(0x8a, 0x8a, 0x92))
            .child(text(format!("Section {i}")))
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let accent = t.accent;

        // The test drivers: raw buttons that push glide requests at the box,
        // the way a caller's own handlers would.
        fn driver(key: &str, y: f32) -> El {
            el().key(key)
                .size(64.0, 28.0)
                .radius(14.0)
                .fill(Color::srgb_u8(0xd4, 0xd4, 0xd8))
                .child(text(key.to_string()))
                .on_press(TxHandler::any(move |tx: &mut Tx| {
                    tx.scroll_to_with("box", 0.0, y, TestSpring::new(0.4, 0.0));
                }))
        }

        // The drift stage: two banners stacked at the same content spot —
        // the static one measures pure layout, the wrapped one carries the
        // drift, and the rect difference reads the drift off.
        let banner = |key: &str| el().key(key).size(280.0, STAGE_H).radius(8.0).fill(accent);
        let stage = row()
            .key("drift-stage")
            .w_full()
            .h(STAGE_H)
            .child(
                parallax(
                    &s.scroll,
                    Parallax::new().key("drift").speed(0.5),
                    banner("drift-banner"),
                )
                .absolute(0.0, 0.0),
            )
            .child(banner("static-banner").absolute(0.0, 0.0));

        // The reveals sit below the fold, so the first frame never reports
        // them in view.
        let reveals = col()
            .key("reveals")
            .w_full()
            .child(scroll_reveal(
                &s.reveal_once,
                ScrollReveal::new().key("reveal-once").root("box"),
                el().key("reveal-once-card")
                    .w_full()
                    .h(SECTION_H)
                    .fill(Color::srgb_u8(0x60, 0x60, 0x68)),
            ))
            .child(scroll_reveal(
                &s.reveal_every,
                ScrollReveal::new()
                    .key("reveal-every")
                    .once(false)
                    .root("box"),
                el().key("reveal-every-card")
                    .w_full()
                    .h(SECTION_H)
                    .fill(Color::srgb_u8(0x50, 0x50, 0x58)),
            ))
            .child(scroll_reveal(
                &s.reveal_reduce,
                ScrollReveal::new()
                    .key("reveal-reduce")
                    .root("box")
                    .reduce_motion(true),
                el().key("reveal-reduce-card")
                    .w_full()
                    .h(SECTION_H)
                    .fill(Color::srgb_u8(0x40, 0x40, 0x48)),
            ));

        let content = col()
            .key("content")
            .w_full()
            .children((0..3).map(section))
            .child(stage)
            .children((3..11).map(section))
            .child(reveals);

        col()
            .w_full()
            .h_full()
            .fill(t.bg)
            .items_center()
            .pt(10.0)
            .gap(8.0)
            .child(
                row()
                    .key("drivers")
                    .gap(8.0)
                    .child(driver("jump-bottom", CONTENT_H - BOX_H))
                    .child(driver("jump-mid", SCROLL_ONE))
                    .child(driver("jump-two", SCROLL_TWO))
                    .child(scroll_to::<S>(
                        &s.scroll,
                        ScrollTo::new().key("top-btn").target(ScrollTarget::Px(0.0)),
                        "Top",
                        &t,
                    )),
            )
            .child(
                col()
                    .key("box-wrap")
                    .w(BOX_W)
                    .h(BOX_H)
                    .child(scroll_area(
                        &s.scroll,
                        ScrollArea::new().key("box").width(BOX_W).height(BOX_H),
                        content,
                    ))
                    .child(
                        scroll_progress_bar(&s.scroll, ScrollProgress::new().key("bar"), &t)
                            .absolute(0.0, 0.0),
                    ),
            )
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

    fn press(rt: &mut Runtime<S>, key: &str) {
        let b = rect(rt, key);
        rt.pointer_down(b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        rt.pointer_up(b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        rt.frame(1.0 / 60.0);
    }

    fn settle(rt: &mut Runtime<S>) {
        for _ in 0..240 {
            rt.frame(1.0 / 60.0);
            if !rt.animating {
                break;
            }
        }
    }

    fn jump(rt: &mut Runtime<S>, key: &str) {
        press(rt, key);
        settle(rt);
    }

    fn shared_cell(state: &ScrollState) -> std::sync::MutexGuard<'_, ScrollShared> {
        state.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn the_area_feeds_the_lanes_and_the_bar_rides_the_progress() {
        let mut rt = Runtime::new(S::default(), view, (360.0, 480.0), env());
        rt.frame(0.0);

        // At rest the lanes read the mount report: offset 0, progress 0, the
        // bar collapsed.
        assert!((rt.state.scroll.progress.get()).abs() < 0.001, "progress 0");
        assert!((rt.state.scroll.offset.get()).abs() < 0.001, "offset 0");
        let bar = rect(&rt, "bar");
        assert!(
            bar[2] < 1.0,
            "the bar presents no width at progress 0: {}",
            bar[2]
        );

        // A glide: the velocity lane moves mid-flight, and the end state is
        // progress 1 with the bar full-width.
        press(&mut rt, "jump-bottom");
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        settle(&mut rt);

        let cell = shared_cell(&rt.state.scroll);
        let (offset, max) = (cell.pos.offset[1], cell.pos.max[1]);
        assert!(
            (offset - (CONTENT_H - BOX_H)).abs() < 1.0,
            "the offset lands clamped at the content end: {offset} ≈ {}",
            CONTENT_H - BOX_H
        );
        assert!(
            (max - (CONTENT_H - BOX_H)).abs() < 1.0,
            "the max is the scrollable range: {max}"
        );
        drop(cell);
        assert!(
            (rt.state.scroll.progress.get() - 1.0).abs() < 0.01,
            "progress 1 at the end: {}",
            rt.state.scroll.progress.get()
        );
        let bar = rect(&rt, "bar");
        assert!(
            (bar[2] - BOX_W).abs() < 2.0,
            "the bar spans the box at progress 1: {} ≈ {BOX_W}",
            bar[2]
        );

        // And back to the top through the port's own scroll-to button.
        jump(&mut rt, "top-btn");
        assert!(
            (rt.state.scroll.progress.get()).abs() < 0.01,
            "the button glided back to progress 0: {}",
            rt.state.scroll.progress.get()
        );
    }

    #[test]
    fn the_parallax_child_drifts_with_its_transit() {
        let mut rt = Runtime::new(S::default(), view, (360.0, 480.0), env());
        rt.frame(0.0);

        // The drift reads off the static banner's rect: same content spot,
        // same transit, the difference is the drift.
        let p_at = |rt: &Runtime<S>| {
            let static_y = rect(rt, "static-banner")[1];
            let box_y = rect(rt, "box")[1];
            (((box_y + BOX_H) - static_y) / (BOX_H + STAGE_H)).clamp(0.0, 1.0)
        };

        jump(&mut rt, "jump-mid");
        let p1 = p_at(&rt);
        let d1 = rect(&rt, "drift-banner")[1] - rect(&rt, "static-banner")[1];
        let want1 = 0.5 * PARALLAX_TRAVEL * (1.0 - 2.0 * p1);
        assert!((d1 - want1).abs() < 1.0, "drift at p={p1}: {d1} ≈ {want1}");

        // A deeper scroll moves the transit, so the drift follows.
        jump(&mut rt, "jump-two");
        let p2 = p_at(&rt);
        let d2 = rect(&rt, "drift-banner")[1] - rect(&rt, "static-banner")[1];
        let want2 = 0.5 * PARALLAX_TRAVEL * (1.0 - 2.0 * p2);
        assert!((d2 - want2).abs() < 1.0, "drift at p={p2}: {d2} ≈ {want2}");
        assert!(
            (p2 - p1).abs() > 0.05 && (d2 - d1).abs() > 5.0,
            "the drift actually moved with the scroll: p {p1} → {p2}, d {d1} → {d2}"
        );
    }

    #[test]
    fn the_once_reveal_hides_below_the_fold_and_latches() {
        let mut rt = Runtime::new(S::default(), view, (360.0, 480.0), env());
        rt.frame(0.0);

        // Hidden below the fold: transparent, risen by beUI's 16 pt (the
        // fade rides the nested layer, the rise the lane).
        let hidden = info(&rt, "reveal-once-card");
        assert!(
            hidden.opacity < 0.01,
            "hidden at opacity 0: {}",
            hidden.opacity
        );
        let rise = rt.state.reveal_once.offset.get();
        assert!(
            (rise[1] - REVEAL_Y).abs() < 0.01,
            "the hidden rest carries the 16 pt rise: {:?}",
            rise
        );

        // Scrolled into view it reveals on the ease-out tween.
        jump(&mut rt, "jump-bottom");
        let shown = info(&rt, "reveal-once-card");
        assert!(
            (shown.opacity - 1.0).abs() < 0.01,
            "revealed at opacity 1: {}",
            shown.opacity
        );
        let rise = rt.state.reveal_once.offset.get();
        assert!(
            rise[1].abs() < 0.01,
            "the rise folded back to the rest: {:?}",
            rise
        );

        // Scrolled away, the once latch holds it shown.
        jump(&mut rt, "jump-mid");
        assert!(
            (info(&rt, "reveal-once-card").opacity - 1.0).abs() < 0.01,
            "the once latch holds past the exit"
        );
    }

    #[test]
    fn the_every_reveal_hides_again_when_it_leaves() {
        let mut rt = Runtime::new(S::default(), view, (360.0, 480.0), env());
        rt.frame(0.0);
        assert!(
            info(&rt, "reveal-every-card").opacity < 0.01,
            "hidden at mount"
        );

        jump(&mut rt, "jump-bottom");
        assert!(
            (info(&rt, "reveal-every-card").opacity - 1.0).abs() < 0.01,
            "revealed in view"
        );

        // Without the latch the exit re-hides it (React's animate flip).
        jump(&mut rt, "jump-mid");
        assert!(
            info(&rt, "reveal-every-card").opacity < 0.01,
            "hidden again past the exit"
        );
    }

    #[test]
    fn the_reduce_reveal_states_the_resting_offset_and_lands_at_once() {
        let mut rt = Runtime::new(S::default(), view, (360.0, 480.0), env());
        rt.frame(0.0);

        // beUI's stated resting offset: transparent at the rest position —
        // no rise while hidden.
        let hidden = info(&rt, "reveal-reduce-card");
        assert!(hidden.opacity < 0.01, "hidden at opacity 0");
        let rise = rt.state.reveal_reduce.offset.get();
        assert!(
            rise[1].abs() < 0.01,
            "no rise under reduced motion: {:?}",
            rise
        );

        // The flip lands at once — no tween.
        jump(&mut rt, "jump-bottom");
        assert!(
            (info(&rt, "reveal-reduce-card").opacity - 1.0).abs() < 0.01,
            "revealed instantly"
        );
    }
}
