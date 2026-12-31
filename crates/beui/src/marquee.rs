//! The beUI `Marquee` section (beui.dev's motion/marquee page), ported from
//! React + Motion to Rune element builders.
//!
//! beUI ships one component here: an infinite strip whose children loop
//! seamlessly left, right, up or down, pausing under the pointer and fading
//! its edges under a gradient mask. This module ports the whole thing —
//! [`marquee`] renders it — with the loop riding the lane the roadmap pointed
//! at: a `Live` offset loop, the `examples/live-values` idiom. beUI's loop is
//! one CSS keyframe animation translating each of two duplicated tracks by
//! `-100% - var(--gap)` over `speed` seconds; Rune's own `Sequence` loops
//! can't express that travel (a pose beat's translate is points, and the beat
//! table is a `'static` slice, so a content-sized loop — the track's width is
//! only known once layout has run — has nothing to author it with). So the
//! strip's clock lives in a caller-owned [`MarqueeState`], the same
//! structural change the split-flap board made: the caller's poll calls
//! [`MarqueeState::tick`] every frame, the phase advances `dt / speed`, and
//! the loop offset — `phase × (measured track size + gap)` — publishes into
//! one [`Live`]`<[f32; 2]>` bound as [`El::live_offset`] on *both* tracks at
//! once. The measurement arrives from an [`El::on_layout_any`] handler on the
//! first track, which feeds the laid-out size into the state's shared cell
//! and says `Tx::live_only`, so the loop runs without a single view rebuild —
//! the offset lands as a latest-wins live publication, the window wakes
//! itself, and an idle gallery stays idle.
//!
//! The two-track structure is beUI's verbatim: both copies of the items sit
//! in one clipped row (or column) a `gap` apart, both translate together, and
//! the wrap from `−(size + gap)` back to `0` lands on the identical frame the
//! duplicate makes seamless — the same continuity beUI's
//! `translateX(-100% - var(--gap))` keyframe buys. `right` and `down` play
//! the same span backwards (beUI's `animation-direction: reverse`), starting
//! a period in so the first frame already reads as the loop's far end. The
//! duplicate track is [`El::inert`] — beUI's `aria-hidden` + `inert` copy —
//! so pointers pass through it and assistive technology reads each item
//! once. Pause on hover is beUI's `pauseOnHover`: an
//! [`El::on_hover_change_any`] flag on the root, and the poll freezes the
//! phase while it's set (the offset publication stays put, so nothing wakes).
//! The edge fade is beUI's `[mask-image:linear-gradient(to_right, transparent,
//! black 12%, black 88%, transparent)]` restated as Rune's normalized
//! [`El::mask_fade_x`] / [`El::mask_fade_y`] — the same box fractions, no
//! measurement needed. Under `reduce_motion` the loop freezes and the copy is
//! dropped outright, like beUI's `motion-reduce` classes (its
//! `motion-reduce:hidden` copy and stopped animation).
//!
//! Deferred from beUI's API with a note: `className` becomes the caller's own
//! builder chaining (the returned root takes width, height and surface knobs
//! from the call site), and beUI's CSS-length `gap` string is a points knob —
//! the default is 16 pt, one rem at Rune's default scale. beUI's
//! reduced-motion fallback scrolls the still strip by hand
//! (`motion-reduce:overflow-x-auto`); a clipped Rune box has no scroll to
//! hand-scroll, so the reduced path shows the list from its start.

use std::sync::{Arc, Mutex, PoisonError};

use rune::{El, Live, Tx, col, el, row};

/// The direction the content scrolls (beUI's `direction` prop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarqueeDirection {
    /// The loop plays forwards: items travel towards the left edge (default).
    #[default]
    Left,
    /// The loop plays backwards: items travel towards the right edge.
    Right,
    /// A vertical loop travelling upwards.
    Up,
    /// A vertical loop travelling downwards.
    Down,
}

/// The measured runtime facts the element handlers write and the poll reads.
#[derive(Debug, Default)]
struct MarqueeShared {
    /// The track's laid-out size along the loop axis, in points — set once
    /// layout has run by the first track's [`El::on_layout_any`] handler.
    travel_size: f32,
    /// Whether the pointer is over the strip (beUI's `pauseOnHover`).
    hovered: bool,
}

/// The caller-owned marquee: beUI's component state plus the loop clock. Hold
/// it in your state, call [`MarqueeState::tick`] from the poll every frame,
/// and hand the state to [`marquee`] in the view. Nothing else is needed —
/// the loop publishes through a [`Live`] binding, so a running strip never
/// rebuilds the view.
///
/// ```
/// # use beui::{MarqueeState, marquee};
/// # use rune::{Cx, El, Tx, text};
/// struct S {
///     strip: MarqueeState,
/// }
///
/// fn view(s: &S, _: &mut Cx<S>) -> El {
///     marquee(&s.strip, vec![text("Hello"), text("World")])
/// }
///
/// fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
///     s.strip.tick(now, tx);
///     false // the loop moves live values; no view rebuild is needed
/// }
/// ```
#[derive(Clone, Debug)]
pub struct MarqueeState {
    key: String,
    direction: MarqueeDirection,
    speed: f32,
    gap: f32,
    fade: bool,
    pause_on_hover: bool,
    reduce_motion: bool,

    /// Measured size and hover flag, shared with the element handlers the
    /// builder installs (they capture an [`Arc`] clone; the poll reads it).
    shared: Arc<Mutex<MarqueeShared>>,
    /// The loop offset both tracks bind as [`El::live_offset`].
    live: Live<[f32; 2]>,
    /// The loop phase, `0.0..1.0` — a full lap is one unit.
    phase: f64,
    /// The clock the last [`MarqueeState::tick`] ran at.
    last_now: Option<f64>,
}

impl Default for MarqueeState {
    fn default() -> Self {
        Self::new()
    }
}

impl MarqueeState {
    /// A strip of beUI's defaults: looping left, one lap every 30 s, 16 pt
    /// gaps, edge fade on, pause on hover on. Nothing moves until the first
    /// [`MarqueeState::tick`].
    pub fn new() -> MarqueeState {
        MarqueeState {
            key: "marquee".into(),
            direction: MarqueeDirection::Left,
            speed: 30.0,
            gap: 16.0,
            fade: true,
            pause_on_hover: true,
            reduce_motion: false,
            shared: Arc::new(Mutex::new(MarqueeShared::default())),
            live: Live::new([0.0, 0.0]),
            phase: 0.0,
            last_now: None,
        }
    }

    /// The strip's element key; both tracks and their items key beneath it.
    pub fn key(mut self, key: impl Into<String>) -> MarqueeState {
        self.key = key.into();
        self
    }

    /// Direction the content scrolls. Default: [`MarqueeDirection::Left`].
    pub fn direction(mut self, direction: MarqueeDirection) -> MarqueeState {
        self.direction = direction;
        self
    }

    /// Seconds for one full loop, so higher is slower. Default: 30.
    pub fn speed(mut self, secs: f32) -> MarqueeState {
        self.speed = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            30.0
        };
        self
    }

    /// Points between items and between the repeated tracks (beUI's `gap`,
    /// `1rem` by default). Default: 16.
    pub fn gap(mut self, pts: f32) -> MarqueeState {
        self.gap = if pts.is_finite() && pts >= 0.0 {
            pts
        } else {
            16.0
        };
        self
    }

    /// Fades the leading and trailing edges with a mask. Default: true.
    pub fn fade(mut self, yes: bool) -> MarqueeState {
        self.fade = yes;
        self
    }

    /// Pauses scrolling while the pointer is over it. Default: true.
    pub fn pause_on_hover(mut self, yes: bool) -> MarqueeState {
        self.pause_on_hover = yes;
        self
    }

    /// Freeze the loop and drop the duplicate track, the way beUI's
    /// `motion-reduce` classes stop the animation and hide the copy. Wire the
    /// system flag from your shell.
    pub fn reduce_motion(mut self, yes: bool) -> MarqueeState {
        self.reduce_motion = yes;
        self
    }

    /// Toggles reduced motion in place, the way a shell syncs the system
    /// `Cx::reduced_motion` flag without rebuilding the state's [`Live`] handle.
    pub fn set_reduce_motion(&mut self, yes: bool) {
        self.reduce_motion = yes;
    }

    /// The measured track size along the loop axis, once layout has reported
    /// it (0 until then).
    pub fn travel(&self) -> f32 {
        self.lock().travel_size
    }

    /// Whether the loop runs vertically (beUI's `up` / `down`).
    pub fn is_vertical(&self) -> bool {
        matches!(
            self.direction,
            MarqueeDirection::Up | MarqueeDirection::Down
        )
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MarqueeShared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Advances the loop to the runtime clock and publishes the track offset.
    /// Call it from the poll every frame; the return says whether the offset
    /// moved (it always returns false for the caller's rebuild flag — the
    /// loop rides a [`Live`] publication and never rebuilds the view).
    pub fn tick(&mut self, now: f64, _tx: &mut Tx) -> bool {
        let dt = self.last_now.map_or(0.0, |t| (now - t).max(0.0));
        self.last_now = Some(now);
        let (hovered, size) = {
            let shared = self.lock();
            (shared.hovered, shared.travel_size)
        };
        let paused = self.reduce_motion || (self.pause_on_hover && hovered);
        if !paused && size > 0.0 && self.speed > 0.0 {
            self.phase = (self.phase + dt / f64::from(self.speed)) % 1.0;
        }
        // One lap: the track's own size plus the seam gap, the distance the
        // duplicate track sits away, so the wrap lands on an identical frame.
        let period = size.max(0.0) + self.gap.max(0.0);
        let run = (self.phase as f32) * period;
        let offset: [f32; 2] = match self.direction {
            MarqueeDirection::Left => [-run, 0.0],
            MarqueeDirection::Right => [run - period, 0.0],
            MarqueeDirection::Up => [0.0, -run],
            MarqueeDirection::Down => [0.0, run - period],
        };
        self.live.set(offset)
    }
}

/// Renders a beUI marquee from the caller's [`MarqueeState`]: the clipped,
/// edge-faded strip holding two `shrink-0` copies of `items` a `gap` apart,
/// both bound to the state's loop offset. The caller sizes the returned root
/// (`w_full`, a fixed height for a vertical strip) and chains any surface
/// styling — beUI's `className` slot.
///
/// ```rust,ignore
/// marquee(&s.strip, logos).w_full()
/// ```
pub fn marquee(state: &MarqueeState, items: impl IntoIterator<Item = El>) -> El {
    let vertical = matches!(
        state.direction,
        MarqueeDirection::Up | MarqueeDirection::Down
    );
    let items: Vec<El> = items.into_iter().collect();
    let key = state.key.clone();

    // beUI's track: `flex shrink-0` with the item gap, one per duplicate, the
    // copy inert (its `aria-hidden` + `inert` attributes). Both bind the one
    // shared loop offset; the first also reports its laid-out size so the
    // poll's period is the content's own.
    let track = |dup: usize| {
        let mut t = if vertical { col() } else { row() };
        t = t
            .key(format!("{key}.track.{dup}"))
            .gap(state.gap)
            .shrink_by(0.0)
            .live_offset(&state.live);
        if dup == 1 {
            t = t.inert();
        } else {
            let shared = state.shared.clone();
            t = t.on_layout_any(move |rect, tx: &mut Tx| {
                let size = if vertical { rect[3] } else { rect[2] };
                let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
                if (shared.travel_size - size).abs() > 0.5 {
                    shared.travel_size = size;
                }
                tx.live_only();
            });
        }
        for (i, item) in items.iter().enumerate() {
            t = t.child(el_item(format!("{key}.track.{dup}.item.{i}"), item.clone()));
        }
        t
    };

    // beUI's root: `relative flex overflow-hidden` with the gap, the fade
    // mask on the loop axis, and pause-on-hover on the whole strip.
    let mut root = if vertical { col() } else { row() };
    root = root.key(key.clone()).gap(state.gap);
    root = if vertical {
        root.clip_y()
    } else {
        root.clip_x()
    };
    if state.fade {
        root = if vertical {
            root.mask_fade_y(0.12, 0.12)
        } else {
            root.mask_fade_x(0.12, 0.12)
        };
    }
    if state.pause_on_hover {
        let shared = state.shared.clone();
        root = root.on_hover_change_any(move |hovered, _: &mut Tx| {
            shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .hovered = hovered;
        });
    }
    root = root.child(track(0));
    // beUI's reduced motion hides the copy outright: a still list shows once.
    if !state.reduce_motion {
        root = root.child(track(1));
    }
    root
}

/// One wrapped item slot (beUI's `<div className="shrink-0">{child}</div>`).
fn el_item(key: String, item: El) -> El {
    el().key(key).shrink_by(0.0).child(item)
}

#[cfg(test)]
mod tests {
    use rune::{Color, Cx, Env, Runtime, Tx, col, el, text};

    use super::*;

    struct S {
        strip: MarqueeState,
    }

    const NAMES: [&str; 3] = ["Alpha", "Bravo", "Charlie"];
    /// One item's slot: an 80 × 24 pill, so the geometry is exact — three of
    /// them a 16 pt gap apart make a 272 pt track and a 288 pt lap.
    const ITEM_W: f32 = 80.0;
    const ITEM_H: f32 = 24.0;
    const GAP: f32 = 16.0;
    const TRACK: f32 = 3.0 * ITEM_W + 2.0 * GAP;
    const PERIOD: f32 = TRACK + GAP;
    const VTRACK: f32 = 3.0 * ITEM_H + 2.0 * GAP;
    const VPERIOD: f32 = VTRACK + GAP;

    fn items() -> Vec<El> {
        NAMES
            .iter()
            .map(|name| {
                el().key(*name)
                    .size(ITEM_W, ITEM_H)
                    .radius(12.0)
                    .fill(Color::WHITE)
                    .center()
                    .child(text(*name).color(Color::BLACK))
            })
            .collect()
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let strip = if s.strip.is_vertical() {
            marquee(&s.strip, items()).w(200.0).h(ITEM_H)
        } else {
            marquee(&s.strip, items()).w(200.0)
        };
        col()
            .size(300.0, 80.0)
            .center()
            .fill(crate::theme::theme(false).bg)
            .child(strip)
    }

    fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
        s.strip.tick(now, tx);
        false
    }

    fn runtime(strip: MarqueeState) -> Runtime<S> {
        let mut rt = Runtime::new(
            S { strip },
            view,
            (300.0, 80.0),
            Env {
                system_dark: false,
                scale: 2.0,
            },
        );
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn try_info(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
    }

    fn drive(rt: &mut Runtime<S>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn the_strip_mounts_two_tracks_and_measures_the_loop() {
        let mut rt = runtime(MarqueeState::new().key("strip").speed(2.0).gap(GAP));
        // The root clips and carries both copies, each item slot keyed.
        let track0 = info(&rt, "strip.track.0");
        assert!(
            track0.rect[2] > 200.0,
            "the track lays out wider than the viewport clips it: {}",
            track0.rect[2]
        );
        // beUI's copy is aria-hidden + inert: the duplicate never takes
        // pointer or keyboard.
        let track1 = info(&rt, "strip.track.1");
        assert!(track1.inert, "the duplicate track is inert");
        assert!(!track0.inert, "the live track reads normally");
        for dup in 0..2 {
            for i in 0..3 {
                assert!(
                    try_info(&rt, &format!("strip.track.{dup}.item.{i}")).is_some(),
                    "item {i} of track {dup} is mounted"
                );
            }
        }
        // The first paint sits at the loop's start.
        let alpha = info(&rt, "strip.track.0.item.0");
        assert!(
            (alpha.rect[0] - 50.0).abs() < 1.0,
            "item 0 starts at the strip's left edge: {}",
            alpha.rect[0]
        );
        // The first track's laid-out size reached the state once layout has
        // reported it: three 80 pt items a 16 pt gap apart.
        drive(&mut rt, 2);
        assert!(
            (rt.state.strip.travel() - TRACK).abs() < 1.0,
            "the track measured {} pt",
            rt.state.strip.travel()
        );
    }

    #[test]
    fn the_loop_travels_half_a_lap_and_wraps_on_the_seam() {
        let mut rt = runtime(MarqueeState::new().key("strip").speed(2.0).gap(GAP));
        // Half a lap in: the live offset has carried the track left by half
        // the lap (144 of 288 pt).
        drive(&mut rt, 60);
        let alpha = info(&rt, "strip.track.0.item.0").rect[0];
        assert!(
            (alpha - (50.0 - PERIOD / 2.0)).abs() < 3.0,
            "half a lap moved item 0 by half the lap: {alpha}"
        );
        // The seam: when the live track wraps back to the start, the copy it
        // replaces sat exactly there the frame before — the hand-off is the
        // duplicate's whole job. Watch for the wrap's own jump and compare
        // the copy's last position with the live track's landing spot.
        let mut prev_live = info(&rt, "strip.track.0.item.0").rect[0];
        let mut prev_copy = info(&rt, "strip.track.1.item.0").rect[0];
        let mut wraps = 0usize;
        for _ in 0..200 {
            drive(&mut rt, 1);
            let live = info(&rt, "strip.track.0.item.0").rect[0];
            if live > prev_live + 100.0 {
                assert!(
                    (prev_copy - live).abs() < 3.0,
                    "the wrap lands where the copy was: copy {prev_copy} vs live {live}"
                );
                wraps += 1;
                if wraps == 2 {
                    break;
                }
            }
            prev_live = live;
            prev_copy = info(&rt, "strip.track.1.item.0").rect[0];
        }
        assert_eq!(wraps, 2, "two laps wrapped within 200 frames");
    }

    #[test]
    fn pause_on_hover_freezes_and_releases() {
        let mut rt = runtime(MarqueeState::new().key("strip").speed(2.0).gap(GAP));
        drive(&mut rt, 10);
        // The pointer comes to rest over the strip; the phase freezes.
        rt.pointer_move(150.0, 40.0);
        drive(&mut rt, 2);
        let frozen = info(&rt, "strip.track.0.item.0").rect[0];
        drive(&mut rt, 30);
        assert!(
            (info(&rt, "strip.track.0.item.0").rect[0] - frozen).abs() < 0.01,
            "hovering holds the loop still: {} vs {frozen}",
            info(&rt, "strip.track.0.item.0").rect[0]
        );
        // Pointer out: the loop picks up where it froze.
        rt.pointer_move(10.0, 10.0);
        drive(&mut rt, 30);
        let resumed = info(&rt, "strip.track.0.item.0").rect[0];
        assert!(
            resumed < frozen - 1.0,
            "the loop resumes leftwards: {resumed} vs {frozen}"
        );
    }

    #[test]
    fn right_runs_the_loop_backwards() {
        let mut rt = runtime(
            MarqueeState::new()
                .key("strip")
                .speed(2.0)
                .gap(GAP)
                .direction(MarqueeDirection::Right),
        );
        drive(&mut rt, 2);
        // The reversed loop starts a lap in: the live track sits off-view
        // left and the copy is the one showing.
        let copy = info(&rt, "strip.track.1.item.0").rect[0];
        assert!(
            (copy - 50.0).abs() < 3.0,
            "the copy shows the reversed loop's far end: {copy}"
        );
        // A quarter lap later the strip has travelled rightwards.
        drive(&mut rt, 30);
        let moved = info(&rt, "strip.track.1.item.0").rect[0];
        assert!(
            moved > copy + PERIOD / 4.0 - 3.0,
            "the reversed loop travels rightwards: {moved}"
        );
    }

    #[test]
    fn vertical_loops_a_column() {
        let mut rt = runtime(
            MarqueeState::new()
                .key("strip")
                .speed(2.0)
                .gap(GAP)
                .direction(MarqueeDirection::Up),
        );
        // A vertical strip is a caller-sized window over a column loop.
        let track = info(&rt, "strip.track.0");
        assert!(
            (track.rect[3] - VTRACK).abs() < 1.0,
            "the column lays out taller than the window clips it: {}",
            track.rect[3]
        );
        drive(&mut rt, 60);
        let alpha = info(&rt, "strip.track.0.item.0");
        assert!(
            (alpha.rect[3] - ITEM_H).abs() < 0.5,
            "the vertical strip keeps its item slots: {:?}",
            alpha.rect
        );
        let top = alpha.rect[1];
        assert!(
            (top - (28.0 - VPERIOD / 2.0)).abs() < 3.0,
            "half a lap moved item 0 up by half the lap: {top}"
        );
    }

    #[test]
    fn reduce_motion_drops_the_copy_and_freezes() {
        let mut rt = runtime(
            MarqueeState::new()
                .key("strip")
                .speed(2.0)
                .gap(GAP)
                .reduce_motion(true),
        );
        assert!(
            try_info(&rt, "strip.track.1").is_none(),
            "the reduced loop drops the duplicate outright"
        );
        drive(&mut rt, 60);
        assert!(
            (info(&rt, "strip.track.0.item.0").rect[0] - 50.0).abs() < 1.0,
            "the reduced loop never moves: {}",
            info(&rt, "strip.track.0.item.0").rect[0]
        );
    }
}
