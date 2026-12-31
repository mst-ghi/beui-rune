//! The beUI `Range Slider` (beui.dev's motion/range-slider/stepped), ported
//! from React + Motion to Rune element builders.
//!
//! beUI ships a stepped slider: a `h-10 rounded-lg bg-muted` track with a
//! tick dot per step, a 4 × 24 pt vertical-bar thumb (`bg-primary`) that
//! bounces (`scaleY: 1.35` on a bouncy spring) while it is dragged, a
//! rounded `bg-primary/15` fill growing behind the thumb, and the shared
//! [`useSlider`](https://beui.dev) hook — controlled/uncontrolled value,
//! step snapping, drag-anywhere-on-the-track, the arrow-key/PageUp/PageDown/
//! Home/End map, and the `:focus-visible` ring on the whole track.
//!
//! The structural change the two runtimes force is the same one the sortable
//! port documented: beUI's hook keeps the value in React state and re-renders
//! per commit, while Rune's builders are pure functions of caller state — so
//! the value lives with the caller (the config carries it, every changed
//! snapped value routes back through `on_change`) and the *motion lanes* live
//! in a caller-owned [`RangeSliderState`]: one smoothed follow for the thumb,
//! one for the fill and one for the grab bounce. That split mirrors the
//! marquee's `MarqueeState` / the wave reveal's `WaveRevealState` — the lives
//! must outlive a single build or every rebuild would reset the springs.
//!
//! The follow rides the collection's smoothed [`Live`] lanes at beUI's exact
//! springs. The thumb position is beUI's `thumbX` map (`8 + (w − 20)·p/100` —
//! the 4 pt bar starts 8 pt inside the track, its *centre* walking the same
//! 10 pt inset path the tick centres do) on [`SPRING_GLIDE`](`crate::motion::SPRING_GLIDE`)
//! (lib/ease.ts's "dragged handles and fills" spring — stiffness 700 /
//! damping 50 / mass 0.5, resolved to Rune's 0.1679 s / −0.2517 in
//! [`crate::motion`]), so the value commits instantly while the *visual*
//! trails the pointer "butterily and never rebounds off an end" — beUI's
//! `useSpring(target, SPRING_GLIDE)` read. The fill is beUI's
//! translate-a-full-fill-inside-the-2px-inset-clip trick (so its rounded cap
//! never stretches), restated as Rune's native [`El::live_w_frac`] lane: the
//! presented width rides `p/100 + (14 − 0.16·p)/(w − 4)` (beUI's verbatim
//! `calc((p − 100)% + 14 − 0.16·p px)` solve), left-anchored at the 2 px
//! inset, and the lane keeps the corner radius circular by construction —
//! the doc's own "narrow pill bars keep round caps" case — so the clip
//! wrapper drops out entirely. The grab bounce is beUI's local
//! `SPRING_BOUNCY` (stiffness 500 / damping 14 / mass 0.7) on
//! [`El::live_scale`]: ζ ≈ 0.374 and Rune's mapping ζ = 1 − bounce (bounce
//! ≥ 0) put the spring at bounce 0.6258, and the bar pops on grab with the
//! same single overshoot Motion's wobble plays.
//!
//! Input carries verbatim. The drag is the track's [`El::on_drag`] (beUI's
//! pointer handlers on the track div — a press on the thumb bubbles to it,
//! which is beUI's own structure): `Drag::x`/`Drag::w` are the pointer and
//! the box in the track's own points, so `commitFromX` is the clamped ratio
//! straight from the event; the press focuses the handle *without* the ring
//! ([`Tx::focus`]`(key, false)` — beUI's `focusFromPointer`), and every
//! commit snaps through [`snap_slider_value`] (beUI's exported
//! `snapSliderValue`, float-noise guards and the max-counts-as-a-candidate
//! rule included). The keyboard map is beUI's `onKeyDown` verbatim —
//! ArrowRight/Up and ArrowLeft/Down one step, PageUp/PageDown ten, Home and
//! End the edges, modifier chords falling through — on the handle, and the
//! focus ring rides [`El::focus_visible_within_ring`] (beUI's
//! `:focus-visible`-driven `outline-2 -outline-offset-2` on the whole track:
//! keyboard focus or a key press lights it, a pointer press never does).
//!
//! Deferred from beUI's API with a note: the per-step tick sound
//! (`sound` + `TICK_GAP_MS` + the pitch ramp — an audio lane the headless
//! port does not exercise, as the toast's sounds noted); `formatValueText`
//! and `aria-valuemin`/`aria-valuemax`/`aria-valuenow` (no rune-el knobs —
//! the `role("slider")` carries the semantics and the caller's label the
//! name); the uncontrolled `defaultValue` mode collapses into the caller's
//! own store (the value *is* theirs; the sortable's controlled-items note);
//! the `w-full` track and its `ResizeObserver` width lane collapse into the
//! [`RangeSlider::width`] knob (beUI's measured 292 pt default); the
//! `active:cursor-grabbing` mid-drag cursor and the `touch-none` /
//! `select-none` touch-action classes have no build-time lane (the grab
//! cursor carries the read); and beUI's `onMouseDown` preventDefault drops
//! out — Rune presses on non-focusable surfaces don't steal focus, and the
//! drag's own `Tx::focus` re-lands the handle regardless.

use std::rc::Rc;

type OnChange<S> = Rc<dyn Fn(&mut S, f32) + 'static>;

use rune::{Cursor, Drag, El, Key, KeyEvent, Live, Mods, Phase, Spring, Tx, el};

use crate::motion::SPRING_GLIDE;
use crate::theme::BeuiTheme;

// ── beUI's constants, verbatim ──────────────────────────────────────────────

/// Track height (`h-10`).
const TRACK_H: f32 = 40.0;
/// Track and fill corner radius (`rounded-lg`).
const RADIUS: f32 = 8.0;
/// The fill's inset from the track's edge (`inset-x-[2px]` — "the rounded
/// fill extends past its left edge" clip trick's 2 px inset).
const INSET: f32 = 2.0;
/// The handle's edge inset ("the 4 px handle starts 8 px inside the track").
const EDGE: f32 = 8.0;
/// The thumb (`w-1` × `h-6`).
const THUMB_W: f32 = 4.0;
const THUMB_H: f32 = 24.0;
/// Tick dot (`size-1`).
const TICK: f32 = 4.0;
/// The tick centres' inset path (`inset-x-[10px]` — the same path the
/// handle's centre walks).
const TICK_INSET: f32 = 10.0;
/// The fill's stub at `p = 0` and its per-percent trim (beUI's
/// `calc(${p − 100}% + ${14 − 0.16·p}px)` constants, verbatim).
const FILL_STUB: f32 = 14.0;
const FILL_TRIM: f32 = 0.16;
/// The grab bounce (`scaleY: dragging ? 1.35 : 1`).
const LIFT: f32 = 1.35;
/// Ticks stop past fifty steps (beUI's `steps <= 50` guard).
const MAX_TICKS: usize = 50;

/// The thumb's grab bounce (range-slider.tsx's local `SPRING_BOUNCY`:
/// stiffness 500 / damping 14 / mass 0.7 — "bouncy grab feedback for the
/// thumb scale only") resolved to Rune's perceptual spring: ω = √(k/m) ≈
/// 26.7261 rad/s, ζ = c / 2√(km) ≈ 0.3742, duration 2π/(ω·√(1−ζ²)) ≈
/// 0.2535 s. Rune's mapping is ζ = 1 − bounce (bounce ≥ 0), so ζ ≈ 0.3742
/// lands at bounce 0.6258 and the bar pops on grab with the same single
/// overshoot Motion's wobble plays.
const SPRING_BOUNCY: Spring = Spring::new(0.2535, 0.6258);

// ── the value math (beUI's useSlider, verbatim) ─────────────────────────────

/// JS `Math.round` (half toward +∞) — Rust's `f32::round` rounds half away
/// from zero, and beUI's snap walks the JS semantics.
fn js_round(v: f32) -> f32 {
    (v + 0.5).floor()
}

/// `Number(v.toFixed(6))` — the 6-decimal round trip beUI guards its grid
/// walks with, so float noise (`0.3 / 0.1` → `2.999…96`) can't drop the
/// last grid point or grow a phantom one.
fn round6(v: f64) -> f64 {
    format!("{v:.6}").parse().unwrap_or(v)
}

/// Nearest legal value on [min, max] for the given step. max counts as a
/// candidate when the step does not divide the range, so a pointer near the
/// end does not snap back onto the last whole step (beUI's exported
/// `snapSliderValue`, verbatim).
#[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN-safe guard: `!(max > min)` also catches NaN.
pub fn snap_slider_value(next: f32, min: f32, max: f32, step: f32) -> f32 {
    // Neither case has a grid to walk. An empty range has exactly one legal
    // point, and a non-positive step only needs a clamp, which also keeps
    // the division below away from zero.
    if !(max > min) {
        return min;
    }
    if !(step > 0.0) {
        return next.clamp(min, max);
    }
    let whole = round6(((max - min) / step) as f64).floor();
    let last_whole = round6(min as f64 + whole * step as f64) as f32;
    let to_grid = (js_round((next - min) / step) * step + min).clamp(min, last_whole);
    let snapped = if last_whole < max && (next - max).abs() <= (next - to_grid).abs() {
        max
    } else {
        to_grid
    };
    round6(snapped as f64) as f32
}

/// The value's percent along the track (the hook's `percent` — `0` on a
/// collapsed range).
fn percent_of(value: f32, lo: f32, hi: f32) -> f32 {
    if hi > lo {
        (value - lo) / (hi - lo) * 100.0
    } else {
        0.0
    }
}

/// The thumb's left edge (beUI's `thumbX`: `8 + max(0, w − 20)·p/100` — the
/// 4 pt bar starts 8 pt inside, its centre walking the 10 pt tick path).
fn thumb_x(percent: f32, w: f32) -> f32 {
    EDGE + (w - 2.0 * TICK_INSET).max(0.0) * percent / 100.0
}

/// The fill's presented width as a fraction of its laid-out box (beUI's
/// `fillX` translate solved into a width: the fill rides `p/100 +
/// (14 − 0.16·p)/(w − 4)`, full coverage at `p ≥ 100`).
fn fill_frac(percent: f32, w: f32) -> f32 {
    if percent >= 100.0 {
        1.0
    } else {
        percent / 100.0 + (FILL_STUB - FILL_TRIM * percent) / (w - 2.0 * INSET)
    }
}

// ── the lanes ───────────────────────────────────────────────────────────────

/// The slider's motion lanes, owned by the caller and shared with the
/// element handlers (the marquee's `MarqueeState` shape): the thumb's
/// smoothed follow, the fill's presented width and the grab bounce. The
/// lives must outlive a single build — a fresh one per rebuild would reset
/// the springs mid-drag — so own one in your state and hand it to every
/// [`range_slider`] call.
pub struct RangeSliderState {
    /// The thumb's follow offset ([`El::live_offset`]).
    thumb: Live<[f32; 2]>,
    /// The fill's presented width fraction ([`El::live_w_frac`]).
    fill: Live<f32>,
    /// The thumb's grab bounce ([`El::live_scale`]).
    lift: Live<f32>,
}

impl Default for RangeSliderState {
    fn default() -> Self {
        Self::new()
    }
}

impl RangeSliderState {
    /// Lanes at rest: the thumb home, the fill empty, the bar unscaled.
    pub fn new() -> RangeSliderState {
        RangeSliderState {
            thumb: Live::new([0.0, 0.0]),
            fill: Live::new(0.0),
            lift: Live::new(1.0),
        }
    }
}

// ── the config ──────────────────────────────────────────────────────────────

/// The range slider's knobs (beUI's `SliderOptions` + `showTicks`, plus the
/// port's width key and reduce-motion wire).
#[derive(Clone, Debug)]
pub struct RangeSlider {
    /// The element key prefix.
    key: String,
    /// The current value (beUI's controlled `value` — the caller owns it and
    /// mirrors every changed snapped value back through `on_change`).
    value: f32,
    /// Lowest value on the track (beUI's `min`, default 0).
    min: f32,
    /// Highest value on the track (beUI's `max`, default 100).
    max: f32,
    /// Increment values snap to (beUI's `step`, default 1).
    step: f32,
    /// Render a tick dot at each step (beUI's `showTicks`, default on).
    show_ticks: bool,
    /// The track's width in pt (beUI's `w-full` + its `ResizeObserver` lane,
    /// collapsed into this knob — the docs demo measures 292 pt).
    width: f32,
    /// Ignores pointer and keyboard input (beUI's `disabled`).
    disabled: bool,
    /// Accessible name for the slider handle (beUI's `aria-label`).
    label: Option<String>,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: the follow and the bounce land at once (beUI's raw `target`).
    reduce_motion: bool,
}

impl Default for RangeSlider {
    fn default() -> Self {
        Self::new()
    }
}

impl RangeSlider {
    /// beUI's defaults: 0..100 by 1, ticks on, the 292 pt demo track,
    /// enabled, unnamed.
    pub fn new() -> RangeSlider {
        RangeSlider {
            key: "slider".to_string(),
            value: 0.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            show_ticks: true,
            width: 292.0,
            disabled: false,
            label: None,
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> RangeSlider {
        self.key = key.into();
        self
    }

    /// Sets the current value (beUI's controlled `value`).
    pub fn value(mut self, value: f32) -> RangeSlider {
        self.value = value;
        self
    }

    /// Sets the lowest value on the track (beUI's `min`).
    pub fn min(mut self, min: f32) -> RangeSlider {
        self.min = min;
        self
    }

    /// Sets the highest value on the track (beUI's `max`).
    pub fn max(mut self, max: f32) -> RangeSlider {
        self.max = max;
        self
    }

    /// Sets the snap increment (beUI's `step`).
    pub fn step(mut self, step: f32) -> RangeSlider {
        self.step = step;
        self
    }

    /// Renders or drops the per-step tick dots (beUI's `showTicks`).
    pub fn show_ticks(mut self, yes: bool) -> RangeSlider {
        self.show_ticks = yes;
        self
    }

    /// Sets the track's width in pt (beUI's `w-full`).
    pub fn width(mut self, pts: f32) -> RangeSlider {
        self.width = pts;
        self
    }

    /// Ignores pointer and keyboard input and washes the track to 50 %
    /// (beUI's `disabled`).
    pub fn disabled(mut self, yes: bool) -> RangeSlider {
        self.disabled = yes;
        self
    }

    /// Names the slider handle (beUI's `aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> RangeSlider {
        self.label = Some(label.into());
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> RangeSlider {
        self.reduce_motion = yes;
        self
    }
}

// ── the builder ─────────────────────────────────────────────────────────────

/// Renders a beUI range slider from the caller's lanes and value: the
/// muted track with the keyboard-focus ring, the growing fill, the per-step
/// tick dots and the bouncing bar thumb. The value lives with the caller —
/// `on_change` receives every *changed* snapped value (React's equal-state
/// bail-out is the caller's `if next != current`).
///
/// ```rust,ignore
/// struct App { value: f32, slider: RangeSliderState }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     let t = beui::theme(false);
///     beui::range_slider(
///         &s.slider,
///         beui::RangeSlider::new().value(s.value).step(5.0).label("Value"),
///         |s: &mut App, v| s.value = v,
///         &t,
///     )
/// }
/// ```
pub fn range_slider<S: 'static>(
    state: &RangeSliderState,
    cfg: RangeSlider,
    on_change: impl Fn(&mut S, f32) + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let w = cfg.width;
    // Collapse inverted or empty ranges and non-positive steps here (beUI's
    // hook guards), so the percent, the ticks and the keyboard maths never
    // divide by zero or walk a NaN grid.
    let lo = cfg.min;
    let hi = if cfg.max > cfg.min { cfg.max } else { cfg.min };
    let stride = if cfg.step > 0.0 { cfg.step } else { 1.0 };
    let current = cfg.value.clamp(lo, hi);
    let percent = percent_of(current, lo, hi);
    let on_change: OnChange<S> = Rc::new(on_change);
    let reduce = cfg.reduce_motion;

    // Publish the build-time read: keyboard and external value changes set
    // the follow targets from here (a fresh mount lands at its value at
    // once), and a drag's own publications land on the same numbers.
    state.thumb.set([thumb_x(percent, w), 0.0]);
    state.fill.set(fill_frac(percent, w));

    // beUI's rounded fill, inside the 2 px inset its trick clips to — the
    // presented width rides the fill lane (live_w_frac keeps the caps
    // circular by construction, so the overflow-hidden wrapper drops out).
    let fill = el()
        .key(format!("{key}.fill"))
        .absolute(INSET, 0.0)
        .size(w - 2.0 * INSET, TRACK_H)
        .radius(RADIUS)
        .fill(t.accent.alpha(0.15))
        .origin(0.0, 0.5)
        .inert();
    let fill = if reduce {
        fill.live_w_frac(&state.fill)
    } else {
        fill.live_w_frac(state.fill.smooth(SPRING_GLIDE))
    };

    // The tick dots — beUI's `Array.from({ length: steps + 1 })` with the
    // floor-through-toFixed guard and the fifty-step cap. Their centres
    // follow the same inset path as the handle's centre.
    let mut track = el()
        .key(key.clone())
        .w(w)
        .h(TRACK_H)
        .radius(RADIUS)
        .fill(t.control_track)
        .focus_visible_within_ring(2.0, -2.0, t.text_secondary)
        .child(fill);
    if cfg.show_ticks {
        let steps = round6(((hi - lo) / stride) as f64).floor();
        if steps > 0.0 && steps <= MAX_TICKS as f64 {
            for i in 0..=(steps as usize) {
                let value = round6(lo as f64 + i as f64 * stride as f64) as f32;
                let tp = percent_of(value, lo, hi);
                let centre = TICK_INSET + (w - 2.0 * TICK_INSET).max(0.0) * tp / 100.0;
                track = track.child(
                    el().key(format!("{key}.tick.{value}"))
                        .absolute(centre - TICK / 2.0, TRACK_H / 2.0 - TICK / 2.0)
                        .size(TICK, TICK)
                        .radius(TICK / 2.0)
                        .fill(t.text.alpha(0.25))
                        .inert(),
                );
            }
        }
    }

    // The bar thumb (beUI's motion.div handle): `h-6 w-1 rounded-full
    // bg-primary`, riding the follow offset and the grab bounce. It owns
    // focus, the role and the keyboard.
    let mut thumb = el()
        .key(format!("{key}.thumb"))
        .role("slider")
        .focusable(!cfg.disabled)
        .size(THUMB_W, THUMB_H)
        .radius(THUMB_W / 2.0)
        .absolute(0.0, TRACK_H / 2.0 - THUMB_H / 2.0)
        .fill(t.accent);
    if let Some(label) = &cfg.label {
        thumb = thumb.label(label.clone());
    }
    thumb = if reduce {
        // beUI's raw `target` — no spring, no bounce.
        thumb.live_offset(&state.thumb)
    } else {
        thumb
            .live_offset(state.thumb.smooth(SPRING_GLIDE))
            .live_scale(state.lift.smooth(SPRING_BOUNCY))
    };

    if cfg.disabled {
        // beUI's `pointer-events-none opacity-50` — the disabled track gates
        // the whole subtree's gestures, and the handle takes no focus.
        track = track.disabled(true).opacity(0.5);
    } else {
        // The drag anywhere on the track (beUI's trackProps): the press
        // focuses the handle without the ring, lifts it and commits at the
        // press point; moves commit the snapped value under the pointer.
        let cell_thumb = state.thumb.clone();
        let cell_fill = state.fill.clone();
        let cell_lift = state.lift.clone();
        let thumb_key = format!("{key}.thumb");
        let value_built = current;
        let on_drag_change = Rc::clone(&on_change);
        track =
            track
                .cursor(Cursor::Grab)
                .on_drag(
                    move |s: &mut S, drag: &mut Drag, tx: &mut Tx| match drag.phase {
                        Phase::Down => {
                            // beUI's onPointerDown: start the drag, focus the handle
                            // (no ring — beUI's focusFromPointer), lift it, commit
                            // at the press point.
                            tx.focus(thumb_key.clone(), false);
                            if !reduce {
                                cell_lift.set(LIFT);
                            }
                            commit_at(
                                drag,
                                &cell_thumb,
                                &cell_fill,
                                lo,
                                hi,
                                stride,
                                w,
                                value_built,
                                s,
                                &on_drag_change,
                                tx,
                            );
                        }
                        Phase::Move => {
                            commit_at(
                                drag,
                                &cell_thumb,
                                &cell_fill,
                                lo,
                                hi,
                                stride,
                                w,
                                value_built,
                                s,
                                &on_drag_change,
                                tx,
                            );
                        }
                        Phase::Up => {
                            // beUI's endDrag: the bounce sets back. Only the live
                            // lane moves, so the frame stays live-only.
                            cell_lift.set(1.0);
                            tx.live_only();
                        }
                    },
                );

        // The keyboard map (beUI's onKeyDown, verbatim): arrows one step,
        // PageUp/PageDown ten, Home and End the edges, modifier chords
        // falling through.
        let value_built = current;
        let on_key_change = Rc::clone(&on_change);
        thumb = thumb.on_key(move |s: &mut S, ev: &KeyEvent, _tx: &mut Tx| {
            if ev.mods != Mods::NONE {
                return false;
            }
            let raw = match ev.key {
                Key::Right | Key::Up => current + stride,
                Key::Left | Key::Down => current - stride,
                Key::PageUp => current + stride * 10.0,
                Key::PageDown => current - stride * 10.0,
                Key::Home => lo,
                Key::End => hi,
                _ => return false,
            };
            let clean = snap_slider_value(raw, lo, hi, stride);
            if clean != value_built {
                on_key_change(s, clean);
            }
            true
        });
    }

    track.child(thumb)
}

/// One drag commit (beUI's `commitFromX` → `commit`): the clamped ratio of
/// the pointer across the measured track snaps to the nearest legal value,
/// the lanes take the new target, and a *changed* value routes back to the
/// caller (an unchanged one keeps the frame live-only, React's bail-out).
#[allow(clippy::too_many_arguments)]
fn commit_at<S: 'static>(
    drag: &Drag,
    thumb: &Live<[f32; 2]>,
    fill: &Live<f32>,
    lo: f32,
    hi: f32,
    stride: f32,
    w: f32,
    value_built: f32,
    s: &mut S,
    on_change: &OnChange<S>,
    tx: &mut Tx,
) {
    if drag.w <= 0.0 {
        return;
    }
    let raw = lo + (drag.x / drag.w).clamp(0.0, 1.0) * (hi - lo);
    let clean = snap_slider_value(raw, lo, hi, stride);
    let percent = percent_of(clean, lo, hi);
    thumb.set([thumb_x(percent, w), 0.0]);
    fill.set(fill_frac(percent, w));
    if clean != value_built {
        on_change(s, clean);
    } else {
        tx.live_only();
    }
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, KeyEvent, Mods, Runtime, col};

    use super::*;
    use crate::theme::theme;

    const W: f32 = 292.0;

    struct S {
        store: RangeSliderState,
        value: f32,
        changes: Vec<f32>,
        step: f32,
        max: f32,
        disabled: bool,
        reduce: bool,
        show_ticks: bool,
    }

    impl Default for S {
        fn default() -> S {
            S {
                store: RangeSliderState::new(),
                value: 0.0,
                changes: Vec::new(),
                step: 5.0,
                max: 100.0,
                disabled: false,
                reduce: false,
                show_ticks: true,
            }
        }
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(range_slider(
                &s.store,
                RangeSlider::new()
                    .value(s.value)
                    .step(s.step)
                    .max(s.max)
                    .show_ticks(s.show_ticks)
                    .disabled(s.disabled)
                    .reduce_motion(s.reduce)
                    .label("Value"),
                |s: &mut S, v| {
                    s.value = v;
                    s.changes.push(v);
                },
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

    /// The window point over the track's local x (the track is the root's
    /// centred 292 pt child).
    fn at(rt: &Runtime<S>, local_x: f32) -> (f32, f32) {
        let (cx, cy) = rt.find("slider").unwrap();
        (cx - W / 2.0 + local_x, cy)
    }

    /// The track's left edge in window points (the centring offset).
    fn left(rt: &Runtime<S>) -> f32 {
        let (cx, _) = rt.find("slider").unwrap();
        cx - W / 2.0
    }

    fn focus_handle(rt: &mut Runtime<S>) {
        rt.try_focus_by_role("slider", "Value")
            .expect("the handle focuses by its label");
    }

    fn key(rt: &mut Runtime<S>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        // The next press must read the rebuilt handler's value.
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn renders_the_track_fill_ticks_and_thumb_at_the_value() {
        let mut rt = Runtime::new(
            S {
                value: 40.0,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);

        // The thumb rides beUI's thumbX map: 8 + 272·0.4 = 116.8, from the
        // track's left edge (the rect is window-space, so the centring
        // offset comes off first).
        let thumb = rect(&rt, "slider.thumb");
        assert!(
            (thumb[0] - left(&rt) - 116.8).abs() < 0.5,
            "thumb at {} ≈ {}",
            thumb[0] - left(&rt),
            116.8
        );
        assert_eq!(thumb[2], THUMB_W, "the bar is 4 pt wide");
        assert_eq!(thumb[3], THUMB_H, "the bar is 24 pt tall");
        let handle = info(&rt, "slider.thumb");
        assert_eq!(handle.role, "slider", "the handle carries the slider role");
        assert_eq!(handle.label.as_deref(), Some("Value"), "and its label");
        assert!(handle.focusable, "and takes focus");

        // The fill's right edge rides 4 pt past the thumb's right edge (the
        // rounded cap never stretches): width = 288·0.4 + 14 − 6.4 = 122.8.
        let fill = rect(&rt, "slider.fill");
        assert!(
            (fill[0] - left(&rt) - INSET).abs() < 0.5
                && (fill[0] + fill[2] - left(&rt) - 124.8).abs() < 0.5,
            "fill spans {} .. {} ≈ 2 .. 124.8",
            fill[0] - left(&rt),
            fill[0] + fill[2] - left(&rt)
        );

        // Step 5 over 0..100: twenty steps, twenty-one dots, centres on the
        // handle's 10 pt inset path.
        let first = rect(&rt, "slider.tick.0");
        let mid = rect(&rt, "slider.tick.50");
        let last = rect(&rt, "slider.tick.100");
        assert!(
            (first[0] + 2.0 - left(&rt) - 10.0).abs() < 0.5,
            "the 0 dot centres at 10"
        );
        assert!(
            (mid[0] + 2.0 - left(&rt) - 146.0).abs() < 0.5,
            "the 50 dot centres mid-track"
        );
        assert!(
            (last[0] + 2.0 - left(&rt) - 282.0).abs() < 0.5,
            "the 100 dot centres at 282"
        );
    }

    #[test]
    fn a_press_jumps_to_the_snapped_value_and_the_thumb_glides_there() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 200.0), env());
        rt.frame(0.0);

        // A press at mid-track commits the value under the pointer.
        let (x, y) = at(&rt, 146.0);
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 50.0, "the press lands on the step grid");
        assert_eq!(rt.state.changes, [50.0], "one change, the snapped value");

        settle(&mut rt);
        let thumb = rect(&rt, "slider.thumb");
        // The glide is asymptotic: the runtime stops animating within a
        // pixel of the target, so the landed check reads a 1 pt band.
        assert!(
            (thumb[0] - left(&rt) - thumb_x(50.0, W)).abs() < 1.0,
            "the thumb glides to the committed value: {} ≈ {}",
            thumb[0] - left(&rt),
            thumb_x(50.0, W)
        );

        // A press off the grid snaps up (34.25 → 35, step 5).
        let (x, y) = at(&rt, 100.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.state.value, 35.0, "34.25 snaps to 35");
        assert_eq!(rt.state.changes, [50.0, 35.0], "the changed values only");
    }

    #[test]
    fn dragging_walks_the_steps_and_the_max_stays_reachable() {
        let mut rt = Runtime::new(
            S {
                step: 4.0,
                max: 10.0,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);

        // The step does not divide the range: the ticks stop at the last
        // whole step (0, 4, 8 — three dots), and the far end still reads max.
        assert!(rt.find("slider.tick.8").is_some(), "the 8 dot mounts");
        assert!(rt.find("slider.tick.10").is_none(), "no dot past the grid");

        // The walk: a press near the end snaps to max (not back onto 8),
        // then the drag walks the grid points down the track.
        let (x, y) = at(&rt, 290.0);
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        let mut last = (x, y);
        for local in [220.0, 146.0, 40.0] {
            let (mx, my) = at(&rt, local);
            rt.pointer_move(mx, my);
            last = (mx, my);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(last.0, last.1);
        settle(&mut rt);
        assert_eq!(rt.state.value, 0.0, "the walk ended at the low edge");
        assert_eq!(rt.state.changes, [10.0, 8.0, 4.0, 0.0], "the walked steps");
    }

    #[test]
    fn keyboard_steps_pages_and_jumps_with_chords_falling_through() {
        let mut rt = Runtime::new(
            S {
                value: 40.0,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);
        focus_handle(&mut rt);
        assert_eq!(
            rt.presented_focus_key(),
            Some("slider.thumb"),
            "the handle focuses by its label"
        );

        key(&mut rt, Key::Right);
        key(&mut rt, Key::Left);
        key(&mut rt, Key::Up);
        key(&mut rt, Key::Down);
        assert_eq!(rt.state.value, 40.0, "the arrows round-trip one step");
        assert_eq!(rt.state.changes, [45.0, 40.0, 45.0, 40.0], "each answers");

        key(&mut rt, Key::PageUp);
        assert_eq!(rt.state.value, 90.0, "PageUp steps ten");
        key(&mut rt, Key::PageDown);
        assert_eq!(rt.state.value, 40.0, "PageDown steps ten back");

        key(&mut rt, Key::End);
        key(&mut rt, Key::Home);
        assert_eq!(rt.state.value, 0.0, "End then Home reach the edges");
        assert_eq!(rt.state.changes.last(), Some(&0.0), "Home landed the last");

        // A modifier chord falls through (beUI's alt/ctrl/meta check).
        rt.key(KeyEvent {
            key: Key::Right,
            mods: Mods {
                ctrl: true,
                ..Mods::NONE
            },
        });
        assert_eq!(rt.state.changes.last(), Some(&0.0), "the chord is ignored");
    }

    #[test]
    fn the_lift_bounces_while_dragging_and_sets_back_on_release() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 200.0), env());
        rt.frame(0.0);
        let (x, y) = at(&rt, 146.0);

        rt.pointer_down(x, y);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        let lifted = info(&rt, "slider.thumb").scale;
        assert!(
            lifted > 1.01 && lifted < 1.5,
            "the bar bounces past the 1.35 target as the spring overshoots ({lifted})"
        );

        rt.pointer_up(x, y);
        settle(&mut rt);
        let settled = info(&rt, "slider.thumb").scale;
        assert!(
            (settled - 1.0).abs() < 0.01,
            "and sets back to 1 ({settled})"
        );
    }

    #[test]
    fn disabled_freezes_the_slider() {
        let mut rt = Runtime::new(
            S {
                value: 40.0,
                disabled: true,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);

        // The handle takes no focus (beUI's tabIndex −1) and the track
        // washes to 50 %.
        assert!(
            rt.try_focus_by_role("slider", "Value").is_err(),
            "the disabled handle refuses focus"
        );
        assert!((info(&rt, "slider").opacity - 0.5).abs() < 0.01, "washed");
        assert!(info(&rt, "slider").disabled, "the track reads disabled");

        // Presses commit nothing.
        let (x, y) = at(&rt, 146.0);
        rt.pointer_down(x, y);
        rt.pointer_move(x + 40.0, y);
        rt.pointer_up(x + 40.0, y);
        settle(&mut rt);
        assert_eq!(rt.state.value, 40.0, "the value never moved");
        assert!(rt.state.changes.is_empty(), "and nothing answered");
    }

    #[test]
    fn reduce_motion_lands_the_follow_at_once_and_skips_the_lift() {
        let mut rt = Runtime::new(
            S {
                value: 0.0,
                reduce: true,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);

        // beUI's raw target: the press point's value lands the thumb at once
        // (the press sits on 35 % of the track, the step-5 snap holds it).
        let (x, y) = at(&rt, thumb_x(35.0, W));
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        let thumb = rect(&rt, "slider.thumb");
        assert!(
            (thumb[0] - left(&rt) - thumb_x(35.0, W)).abs() < 0.5,
            "no glide — the thumb sits at its value ({})",
            thumb[0] - left(&rt)
        );
        assert!(
            (info(&rt, "slider.thumb").scale - 1.0).abs() < 0.01,
            "and the bar never lifts"
        );
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.state.value, 35.0, "the value still committed");
    }

    #[test]
    fn snap_slider_value_guards_the_degenerate_ranges() {
        // An empty range has exactly one legal point.
        assert_eq!(snap_slider_value(50.0, 0.0, 0.0, 1.0), 0.0);
        assert_eq!(snap_slider_value(50.0, 10.0, 5.0, 1.0), 10.0);
        // A non-positive step only clamps.
        assert_eq!(snap_slider_value(150.0, 0.0, 100.0, 0.0), 100.0);
        assert_eq!(snap_slider_value(-5.0, 0.0, 100.0, -1.0), 0.0);
        // The 0.3 / 0.1 float-noise case keeps its last dot.
        assert!(
            (snap_slider_value(0.3, 0.0, 0.3, 0.1) - 0.3).abs() < 1e-6,
            "the grid walks through the toFixed round trip"
        );
        // Grid points land on themselves.
        assert_eq!(snap_slider_value(35.0, 0.0, 100.0, 5.0), 35.0);
    }
}
