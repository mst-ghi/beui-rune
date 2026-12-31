//! The beUI `Adaptive Stepper` (beui.dev's motion/adaptive-stepper), ported
//! from React + Motion to Rune element builders.
//!
//! beUI ships a quantity stepper: a 216 × 48 pt fieldset where three rounded
//! surfaces ride one liquid-glass filter — a minus button, the value pill and
//! a plus button. Stepping past an edge slides that button inward under the
//! pill (which stretches across the freed space) while the button's glyph
//! fades under a 2 px blur; the number itself rolls over in the step's
//! direction (the incoming digit lands from 32 % below or above under a
//! 2 px blur at 0.35 opacity, the outgoing one lifts out the other way, beUI's
//! `AnimatePresence mode="popLayout"` swap), and every surface morph rides the
//! liquid email reference's deliberately elastic separation curve — a 600 ms
//! tween on `cubic-bezier(0.22, 1.3, 0.71, 1)` (the `y = 1.3` control point
//! peaks at ≈ 1.03, the "the pill leaves like a droplet letting go" read).
//!
//! The structural change the runtimes force is the collection's
//! caller/store split (the range-slider port's answer): beUI's hook keeps the
//! value in React state and re-renders per commit, while Rune's builders are
//! pure functions of caller state — so the value lives with the caller (the
//! config carries it, every changed value routes back through `on_change`)
//! and the *motion lanes* live in a caller-owned [`AdaptiveStepperState`]:
//! the two buttons' offsets, the pill's offset and presented width, the
//! number's centre shift and the two glyphs' fade/blur pair. The lives must
//! outlive a single build or every rebuild would reset the tweens mid-morph —
//! the marquee's `MarqueeState` shape.
//!
//! The liquid filter itself is the port's one deferred lane: beUI's
//! `Liquid` paints each item's silhouette into a shared SVG layer that runs
//! `feGaussianBlur` (σ 8) → an alpha-only `feColorMatrix` (contrast 22,
//! intercept −8.67) → the source atop, so neighbouring surfaces merge like
//! metaballs and the pill stretches between the buttons as a single
//! connected blob. Rune's [`El::color_matrix`] is a zero-layer per-element
//! colour fast path — it cannot threshold the *composited* alpha of a group
//! the way the SVG chain does, and there is no cross-element blur→contrast
//! filter chain yet (the loader's static border dashes and the scroll kit's
//! circle progress set the same precedent). The port keeps the choreography
//! verbatim — every surface slides and stretches on the elastic curve — and
//! folds the liquid's `fill` into the items themselves: each pill carries its
//! own background fill (beUI's items are transparent and let the filtered
//! blob provide the surface), so the read is three rounded surfaces morphing
//! in lockstep instead of one merging blob.
//!
//! Everything else carries verbatim. The geometry map is beUI's
//! `AdaptiveStepperValue` table — the pill lays out at the full 216 pt and
//! presents `x 0 / 64`, `w 216 / 152 / 88` per edge state through
//! [`El::live_w_frac`] (left-anchored, so the corner radius stays circular —
//! the range-slider fill's trick), the hidden button slides to its
//! under-the-pill slot (the minus to 32, the plus back to 136), and the
//! number's centre rides its own lane so it stays centred in the *presented*
//! pill (paint-only — no per-frame relayout). The step math is beUI's
//! `nextStep` verbatim: the `Math.floor`/`Math.ceil` grid walk with the
//! ±1e-10 float guards and the `toFixed(10)` round trip, the max clamped
//! into the up-step and the min into the down-step, so a range the step does
//! not divide stays reachable from both ends. The roll is the alert's
//! keyed-layer swap: the number's layer re-keys per value, the incoming one
//! enters from `+32 % · direction` (0.35 opacity, 2 px blur, 0.18 s
//! ease-out), the outgoing one lifts out the other way (0.12 s) through the
//! slot's child exit, and beUI's `initial={false}` becomes a history gate —
//! a fresh mount lands at its value without a flight, the store's first
//! build carries no roll. The press squash is beUI's
//! `whileTap { scale: 0.94 }` on the resolved
//! [`SPRING_PRESS`](`crate::motion::SPRING_PRESS`), the glyph fades ride
//! beUI's 0.15 s ease-out through [`El::live_opacity`] + [`El::live_blur`],
//! and the `:focus-visible` ring maps to
//! [`El::focus_visible_within_ring`] on each button. The keyboard edge
//! hand-off is beUI's `commit(restoreFocus)` verbatim: a key-activated step
//! that lands on an edge re-focuses the *other* button through
//! [`Tx::focus`] (at the top the minus, at the bottom the plus — the still
//! visible one), so keyboard walks keep a live Tab stop; the pointer path
//! never moves focus (beUI's `event.detail === 0` check). The accessible
//! read is beUI's sr-only legend and `output`: the root carries the
//! "{label}. Current value: {value}" summary as its group name and the value
//! element is a polite `status` whose label is the formatted value.
//!
//! Deferred from beUI's API with a note: the i18n `formatNumber` lane (the
//! locale's thousands separators — the port formats the cleaned value plain;
//! `formatValueText` has no rune-el knob, the status label carries the read);
//! the uncontrolled `defaultValue` mode collapses into the caller's own store
//! (the value *is* theirs, the sortable's controlled-items note); the hidden
//! form `name` input (no form layer); the `labels` i18n overrides survive as
//! the [`StepperLabels`] knob while `LocaleProvider` composes at the call
//! site; and the pointer/keyboard split rides the port's own `on_press`
//! (pointer) / `on_key` (Enter and Space) pair — Rune follows AppKit, where
//! Space presses the focused control and Return goes to the default button
//! unless the shell sets `Cx::press_on_return`, so the port's key path covers
//! both keys itself and the shell knob stays the caller's.

use std::cell::Cell;
use std::rc::Rc;

type OnChange<S> = Rc<dyn Fn(&mut S, f32) + 'static>;

use rune::tok::type_;
use rune::{
    Curve, Easing, Effect, El, Key, KeyEvent, Live, LiveRegion, Mods, TextStyle, Transition, Tx,
    Vec2, el, text,
};

use crate::motion::SPRING_PRESS;
use crate::theme::BeuiTheme;

// ── beUI's constants, verbatim ──────────────────────────────────────────────

/// The fieldset (`h-12 w-[13.5rem]`).
const ROOT_W: f32 = 216.0;
const ROOT_H: f32 = 48.0;
/// Every surface is a 48 pt circle-cornered pill (`size-full`, `radius 24`).
const ITEM: f32 = 48.0;
const RADIUS: f32 = 24.0;
/// The buttons' home and under-the-pill slots (`x` 0 / 32, 136 / 168).
const DEC_HOME: f32 = 0.0;
const DEC_HIDDEN: f32 = 32.0;
const INC_HOME: f32 = 168.0;
const INC_HIDDEN: f32 = 136.0;
/// The value pill's geometry table (`AdaptiveStepperValue`'s `geometry`).
const VALUE_X_EDGE: f32 = 64.0;
const VALUE_W_FULL: f32 = 216.0;
const VALUE_W_EDGE: f32 = 152.0;
const VALUE_W_MID: f32 = 88.0;
/// The action glyph (`size-5`, lucide's 2.5 stroke at 20 pt over the 24 grid).
const GLYPH: f32 = 20.0;
const GLYPH_STROKE: f32 = 2.1;
const GLYPH_LEN: f32 = 11.7;
/// The value read (`text-lg font-medium tabular-nums`, `leading-none`).
const VALUE_FONT: TextStyle = TextStyle {
    size: 18.0,
    weight: 500.0,
    line_height: 18.0,
    tracking: 0.0,
    features: "'tnum' 1",
    ..type_::BODY
};
/// The roll span's box (`min-h-[1.1em]`) and its 32 % travel.
const ROLL_TRAVEL: f32 = 6.34;
/// The roll's blur (`blur(2px)` on both faces).
const ROLL_BLUR: f32 = 2.0;
/// The glyph fade's blur (the hidden state's `blur(2px)`).
const GLYPH_BLUR: f32 = 2.0;
/// The press squash (`whileTap { scale: 0.94 }`).
const PRESS_SQUASH: f32 = 0.94;

/// The liquid separation curve (beUI's `STEPPER_LIQUID_TRANSITION`:
/// duration 600 ms on `cubic-bezier(0.22, 1.3, 0.71, 1)` — the elastic
/// control point peaks at ≈ 1.03 of the distance, the droplet read).
const STEPPER_LIQUID: Curve = Curve::Tween {
    duration: 0.6,
    easing: Easing::cubic(0.22, 1.3, 0.71, 1.0),
};
/// The glyph fade (`duration: 0.15, ease: EASE_OUT`).
const GLYPH_FADE: Curve = Curve::Tween {
    duration: 0.15,
    easing: Easing::EASE_OUT,
};
/// The roll's enter (`duration: 0.18`) and exit (`0.12`), both ease-out.
const ROLL_ENTER: Curve = Curve::Tween {
    duration: 0.18,
    easing: Easing::EASE_OUT,
};
const ROLL_EXIT: Curve = Curve::Tween {
    duration: 0.12,
    easing: Easing::EASE_OUT,
};

// ── the value math (beUI's AdaptiveStepper, verbatim) ───────────────────────

/// `Number(value.toFixed(10))` — the 10-decimal round trip beUI guards its
/// step walks with, so float noise can't grow a phantom grid point.
fn clean_number(value: f32) -> f32 {
    format!("{value:.10}").parse().unwrap_or(value)
}

/// beUI's `nextStep`: one grid step up or down, the up-step clamped into
/// `max` and the down-step into `min`, each through the `toFixed(10)` round
/// trip. The ±1e-10 guards keep a value already on the grid from walking
/// half a step (the `0.3 / 0.1` noise), and the clamps keep a range the step
/// does not divide reachable from both ends (`step 2` over `0..5`: up from
/// 4 lands on 5, down from 5 lands on 4).
pub fn next_stepper_step(value: f32, direction: f32, min: f32, max: f32, step: f32) -> f32 {
    if direction > 0.0 {
        let next_index = ((value - min) / step + 1e-10).floor() + 1.0;
        clean_number((min + next_index * step).min(max))
    } else {
        let previous_index = ((value - min) / step - 1e-10).ceil() - 1.0;
        clean_number((min + previous_index * step).max(min))
    }
}

/// beUI's `clamp` (the fieldset's own helper).
fn clamp(value: f32, min: f32, max: f32) -> f32 {
    value.min(max).max(min)
}

/// The formatted value read. beUI reaches for its locale `formatNumber`
/// (thousands separators per `useLocale`); the port formats the cleaned
/// value plain — an integral value renders without a decimal point, a
/// fractional one trims the `toFixed(10)` tail.
fn format_value(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    // The display lane trims at 6 decimals (the collection's `toFixed(6)`
    // round trip — f32's ~7 significant digits make a 10-decimal trip a
    // no-op for the noise, so the display read sheds it at 6).
    let value: f32 = format!("{value:.6}").parse().unwrap_or(value);
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        let raw = format!("{value:.6}");
        let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
        if trimmed.is_empty() || trimmed == "-" {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

/// The value pill's `AdaptiveStepperValue` geometry table: the x and width
/// per edge state (`atMin && atMax` spans the whole fieldset; one edge
/// frees 64 pt for the pill's stretch into its slot).
fn value_geometry(at_min: bool, at_max: bool) -> (f32, f32) {
    match (at_min, at_max) {
        (true, true) => (0.0, VALUE_W_FULL),
        (true, false) => (0.0, VALUE_W_EDGE),
        (false, true) => (VALUE_X_EDGE, VALUE_W_EDGE),
        (false, false) => (VALUE_X_EDGE, VALUE_W_MID),
    }
}

/// The number's centre shift for a presented width: the pill lays out at
/// the full 216 pt (its centre at 108) and the offset lane already carries
/// the pill to `x`, so the slot shifts by `presented width / 2 − 108` to
/// stay centred in the *presented* box.
fn centre_shift(vw: f32) -> f32 {
    vw / 2.0 - VALUE_W_FULL / 2.0
}

// ── the lanes ───────────────────────────────────────────────────────────────

/// The stepper's motion lanes (the marquee's `MarqueeState` shape minus the
/// step history): the two buttons' offsets, the pill's offset / presented
/// width / number centre and the two glyphs' fade pair — every [`Live`]
/// cell the build seeds and the handlers commit to.
#[derive(Clone)]
struct Lanes {
    dec_x: Live<[f32; 2]>,
    inc_x: Live<[f32; 2]>,
    value_x: Live<[f32; 2]>,
    value_w: Live<f32>,
    value_c: Live<[f32; 2]>,
    dec_icon: Live<f32>,
    inc_icon: Live<f32>,
    dec_blur: Live<f32>,
    inc_blur: Live<f32>,
}

impl Lanes {
    fn new() -> Lanes {
        Lanes {
            dec_x: Live::new([DEC_HOME, 0.0]),
            inc_x: Live::new([INC_HOME, 0.0]),
            value_x: Live::new([0.0, 0.0]),
            value_w: Live::new(1.0),
            value_c: Live::new([0.0, 0.0]),
            dec_icon: Live::new(1.0),
            inc_icon: Live::new(1.0),
            dec_blur: Live::new(0.0),
            inc_blur: Live::new(0.0),
        }
    }

    /// Writes the geometry and glyph lanes for a value (the build-time seed
    /// and the handlers' commit path — beUI's per-render `style` recompute).
    fn publish(&self, value: f32, lo: f32, hi: f32) {
        let at_min = value <= lo;
        let at_max = value >= hi;
        let (vx, vw) = value_geometry(at_min, at_max);
        self.dec_x
            .set([if at_min { DEC_HIDDEN } else { DEC_HOME }, 0.0]);
        self.inc_x
            .set([if at_max { INC_HIDDEN } else { INC_HOME }, 0.0]);
        self.value_x.set([vx, 0.0]);
        self.value_w.set(vw / VALUE_W_FULL);
        self.value_c.set([centre_shift(vw), 0.0]);
        self.dec_icon.set(if at_min { 0.0 } else { 1.0 });
        self.inc_icon.set(if at_max { 0.0 } else { 1.0 });
        self.dec_blur.set(if at_min { GLYPH_BLUR } else { 0.0 });
        self.inc_blur.set(if at_max { GLYPH_BLUR } else { 0.0 });
    }
}

/// The stepper's motion lanes, owned by the caller and shared with the
/// element handlers (the marquee's `MarqueeState` shape). The lives must
/// outlive a single build — a fresh one per rebuild would reset the tweens
/// mid-morph — so own one in your state and hand it to every
/// [`adaptive_stepper`] call.
pub struct AdaptiveStepperState {
    /// The geometry and glyph lanes.
    lanes: Lanes,
    /// The previous value (`previousValueRef`) — the roll's direction
    /// source, read and advanced per build.
    last: Cell<f32>,
    /// The step direction the current roll rides (kept once set: the roll's
    /// enter and exit effects attach per build, and re-reading a transient
    /// 0 mid-flight would retarget the enter's travel — beUI's transient
    /// `StepDirection` is only read at the re-key this lane serves).
    direction: Cell<f32>,
}

impl Default for AdaptiveStepperState {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptiveStepperState {
    /// Lanes at rest, no step history: a fresh mount lands at its value at
    /// once (the first build seeds every lane and carries no roll flight —
    /// beUI's `AnimatePresence initial={false}`).
    pub fn new() -> AdaptiveStepperState {
        AdaptiveStepperState {
            lanes: Lanes::new(),
            last: Cell::new(f32::NAN),
            direction: Cell::new(1.0),
        }
    }

    /// Reads and advances the step history: the direction of the change
    /// this build observes, or the carried one when the value is unchanged
    /// (beUI's `useLayoutEffect` bookkeeping — the transient 0 renders only
    /// between changes, and the re-key this lane serves never happens then).
    fn roll_direction(&self, value: f32) -> f32 {
        let previous = self.last.get();
        if previous.is_nan() {
            // First build: seed the history, no roll (the initial mount).
            self.last.set(value);
            self.direction.get()
        } else if value != previous {
            let direction = if value > previous { 1.0 } else { -1.0 };
            self.last.set(value);
            self.direction.set(direction);
            direction
        } else {
            self.direction.get()
        }
    }

    /// Whether the store has step history (the roll's `initial={false}`
    /// gate: the first build mounts its number layer without a flight).
    fn has_history(&self) -> bool {
        !self.last.get().is_nan()
    }
}

// ── the config ──────────────────────────────────────────────────────────────

/// The stepper's strings (beUI's `adaptiveStepperMessages` + the `labels`
/// override knob; `{label}` and `{value}` fill the summary).
#[derive(Clone, Debug)]
pub struct StepperLabels {
    /// The accessible name default (`"Quantity"`).
    pub label: String,
    /// The group's summary read (`"{label}. Current value: {value}"`).
    pub summary: String,
    /// The minus button's name (`"Decrease value"`).
    pub decrease: String,
    /// The plus button's name (`"Increase value"`).
    pub increase: String,
}

impl Default for StepperLabels {
    fn default() -> Self {
        StepperLabels {
            label: "Quantity".to_string(),
            summary: "{label}. Current value: {value}".to_string(),
            decrease: "Decrease value".to_string(),
            increase: "Increase value".to_string(),
        }
    }
}

impl StepperLabels {
    /// beUI's `t("summary", { label, value })`: the placeholders filled in.
    fn render_summary(&self, label: &str, value: &str) -> String {
        self.summary
            .replace("{label}", label)
            .replace("{value}", value)
    }
}

/// The stepper's knobs (beUI's `AdaptiveStepperProps`, plus the port's
/// reduce-motion wire).
#[derive(Clone, Debug)]
pub struct AdaptiveStepper {
    /// The element key prefix.
    key: String,
    /// The current value (beUI's controlled `value` — the caller owns it
    /// and mirrors every changed value back through `on_change`).
    value: f32,
    /// Lowest allowed value (beUI's `min`, default 0).
    min: f32,
    /// Highest allowed value (beUI's `max`, default 10).
    max: f32,
    /// Amount each press adds or removes (beUI's `step`, default 1).
    step: f32,
    /// Disables both buttons (beUI's `disabled`).
    disabled: bool,
    /// Accessible name for the stepper (beUI's `aria-label`; falls back to
    /// the labels' `label`).
    label: Option<String>,
    /// The strings knob (beUI's `labels`).
    labels: StepperLabels,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: the morphs land at once (raw targets), the roll swaps without
    /// a flight, and the press squash never arms (beUI's raw-`target`
    /// branch).
    reduce_motion: bool,
}

impl Default for AdaptiveStepper {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptiveStepper {
    /// beUI's defaults: 0..10 by 1, enabled, the English strings.
    pub fn new() -> AdaptiveStepper {
        AdaptiveStepper {
            key: "stepper".to_string(),
            value: 0.0,
            min: 0.0,
            max: 10.0,
            step: 1.0,
            disabled: false,
            label: None,
            labels: StepperLabels::default(),
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> AdaptiveStepper {
        self.key = key.into();
        self
    }

    /// Sets the current value (beUI's controlled `value`).
    pub fn value(mut self, value: f32) -> AdaptiveStepper {
        self.value = value;
        self
    }

    /// Sets the lowest allowed value (beUI's `min`).
    pub fn min(mut self, min: f32) -> AdaptiveStepper {
        self.min = min;
        self
    }

    /// Sets the highest allowed value (beUI's `max`).
    pub fn max(mut self, max: f32) -> AdaptiveStepper {
        self.max = max;
        self
    }

    /// Sets the step increment (beUI's `step`).
    pub fn step(mut self, step: f32) -> AdaptiveStepper {
        self.step = step;
        self
    }

    /// Disables both buttons (beUI's `disabled`).
    pub fn disabled(mut self, yes: bool) -> AdaptiveStepper {
        self.disabled = yes;
        self
    }

    /// Names the stepper (beUI's `aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> AdaptiveStepper {
        self.label = Some(label.into());
        self
    }

    /// Overrides any built-in string (beUI's `labels`).
    pub fn labels(mut self, labels: StepperLabels) -> AdaptiveStepper {
        self.labels = labels;
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> AdaptiveStepper {
        self.reduce_motion = yes;
        self
    }
}

// ── the builder ─────────────────────────────────────────────────────────────

/// The per-handler step context: the lanes, the build-time read and the
/// focus targets, cloned per handler (the range-slider's `commit_at`
/// bookkeeping, shared by the pointer and keyboard paths).
struct Stepper<S: 'static> {
    lanes: Lanes,
    current: f32,
    lo: f32,
    hi: f32,
    stride: f32,
    disabled: bool,
    on_change: OnChange<S>,
    dec_key: String,
    inc_key: String,
}

impl<S: 'static> Clone for Stepper<S> {
    fn clone(&self) -> Self {
        Stepper {
            lanes: self.lanes.clone(),
            current: self.current,
            lo: self.lo,
            hi: self.hi,
            stride: self.stride,
            disabled: self.disabled,
            on_change: Rc::clone(&self.on_change),
            dec_key: self.dec_key.clone(),
            inc_key: self.inc_key.clone(),
        }
    }
}

impl<S: 'static> Stepper<S> {
    /// One step (beUI's `decrement`/`increment` → `commit`, verbatim): the
    /// disabled and edge guards, the `nextStep` walk, the lanes' new
    /// targets, and a *changed* value routing back to the caller. A
    /// key-activated step that lands on an edge re-focuses the other
    /// button (beUI's `restoreFocus` branch — the rAF lands on the rebuilt
    /// tree here, Rune rebuilds synchronously).
    fn step(&self, s: &mut S, direction: f32, restore_focus: bool, tx: &mut Tx) {
        if self.disabled
            || (direction < 0.0 && self.current <= self.lo)
            || (direction > 0.0 && self.current >= self.hi)
        {
            return;
        }
        let next = clamp(
            next_stepper_step(self.current, direction, self.lo, self.hi, self.stride),
            self.lo,
            self.hi,
        );
        if next == self.current {
            return;
        }
        self.lanes.publish(next, self.lo, self.hi);
        if restore_focus {
            // beUI's rAF check: landed at the upper edge → the minus; the
            // lower edge → the plus (the still visible one).
            if next >= self.hi {
                tx.focus(self.dec_key.clone(), true);
            } else if next <= self.lo {
                tx.focus(self.inc_key.clone(), true);
            }
        }
        (self.on_change)(s, next);
    }
}

/// Renders a beUI adaptive stepper from the caller's lanes and value: the
/// liquid choreography (three pill surfaces morphing on the elastic
/// separation curve), the minus/plus buttons with their fading glyphs and
/// press squash, the rolling value, and the keyboard edge hand-off. The
/// value lives with the caller — `on_change` receives every changed value
/// (React's equal-state bail-out is the caller's `if next != current`).
///
/// ```rust,ignore
/// struct App { value: f32, stepper: AdaptiveStepperState }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     let t = beui::theme(false);
///     beui::adaptive_stepper(
///         &s.stepper,
///         beui::AdaptiveStepper::new().value(s.value).min(0.0).max(3.0).label("Guests"),
///         |s: &mut App, v| s.value = v,
///         &t,
///     )
/// }
/// ```
pub fn adaptive_stepper<S: 'static>(
    state: &AdaptiveStepperState,
    cfg: AdaptiveStepper,
    on_change: impl Fn(&mut S, f32) + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    // beUI's hook guards: the range collapses onto its lower bound and a
    // non-positive or non-finite step falls back to 1, so the maths never
    // walks a NaN grid.
    let lo = if cfg.min.is_finite() { cfg.min } else { 0.0 };
    let supplied_max = if cfg.max.is_finite() { cfg.max } else { lo };
    let hi = if supplied_max > lo { supplied_max } else { lo };
    let stride = if cfg.step.is_finite() && cfg.step > 0.0 {
        cfg.step
    } else {
        1.0
    };
    let current = clamp(if cfg.value.is_finite() { cfg.value } else { lo }, lo, hi);
    let reduce = cfg.reduce_motion;
    let aria_label = cfg
        .label
        .clone()
        .unwrap_or_else(|| cfg.labels.label.clone());
    let value_str = format_value(current);

    // The roll's direction and the `initial={false}` gate (the store's
    // history), read before the lanes publish.
    let direction = state.roll_direction(current);
    let has_history = state.has_history();

    // The build-time seed: the lanes take the value's geometry targets (a
    // fresh mount lands at its value at once).
    state.lanes.publish(current, lo, hi);

    let dec_key = format!("{key}.dec");
    let inc_key = format!("{key}.inc");

    // The shared step context, cloned per handler.
    let stepper = Stepper::<S> {
        lanes: state.lanes.clone(),
        current,
        lo,
        hi,
        stride,
        disabled: cfg.disabled,
        on_change: Rc::new(on_change),
        dec_key: dec_key.clone(),
        inc_key: inc_key.clone(),
    };

    // The rolling value (beUI's `AdaptiveStepperValue`): the pill lays out
    // at the full 216 pt and presents its geometry through the lanes — the
    // offset, the left-anchored width fraction (the range-slider fill's
    // trick, round caps by construction) and the number's centre shift.
    // The pill paints last, over the button sliding under it.
    let mut pill = el()
        .key(format!("{key}.value"))
        .role("status")
        .label(format_value(current))
        .live_region(LiveRegion::Polite)
        .absolute(0.0, 0.0)
        .size(VALUE_W_FULL, ITEM)
        .radius(RADIUS)
        .fill(t.bg)
        .origin(0.0, 0.5)
        .center();
    pill = if reduce {
        pill.live_offset(&state.lanes.value_x)
            .live_w_frac(&state.lanes.value_w)
    } else {
        pill.live_offset(state.lanes.value_x.smooth_with(STEPPER_LIQUID))
            .live_w_frac(state.lanes.value_w.smooth_with(STEPPER_LIQUID))
    };

    // The roll: the slot clips the line and keeps the accessible read off
    // the visual layer (beUI's sr-only valueText inside an aria-hidden
    // span), the opacity-0 sizer keeps the slot wide across the swap (the
    // action-swap port's sizer, beUI's popLayout), and the keyed layer
    // plays the direction roll — enter from `+32 % · direction` at 0.35
    // opacity under a 2 px blur (0.18 s ease-out), exit out the other way
    // (0.12 s) through the slot's child exit. Reduce motion or a first
    // mount swaps without a flight (beUI's `initial={false}`).
    let mut roll_slot = el()
        .key(format!("{key}.roll"))
        .a11y_hidden()
        .clip_y()
        .child(
            text(value_str.clone())
                .key(format!("{key}.roll.sizer"))
                .font(VALUE_FONT)
                .color(t.text)
                .opacity(0.0),
        );
    roll_slot = if reduce {
        roll_slot.live_offset(&state.lanes.value_c)
    } else {
        roll_slot.live_offset(state.lanes.value_c.smooth_with(STEPPER_LIQUID))
    };
    let roll_layer = el()
        .key(format!("{key}.roll.{value_str}"))
        .absolute(0.0, 0.0)
        .child(text(value_str).font(VALUE_FONT).color(t.text));
    if reduce || !has_history {
        pill = pill.child(roll_slot.child(roll_layer.transition(Transition::none())));
    } else {
        let exit = Transition {
            removal: Effect {
                offset: Vec2::new(0.0, -ROLL_TRAVEL * direction),
                opacity: 0.0,
                blur: ROLL_BLUR,
                ..Effect::IDENTITY
            },
            ..Transition::opacity()
        };
        let enter = Transition {
            insertion: Effect {
                offset: Vec2::new(0.0, ROLL_TRAVEL * direction),
                opacity: 0.35,
                blur: ROLL_BLUR,
                ..Effect::IDENTITY
            },
            removal: Effect {
                offset: Vec2::new(0.0, -ROLL_TRAVEL * direction),
                opacity: 0.0,
                blur: ROLL_BLUR,
                ..Effect::IDENTITY
            },
            ..Transition::opacity()
        };
        pill = pill.child(
            roll_slot
                .child_exit(exit)
                .child_exit_motion(ROLL_EXIT)
                .child(
                    roll_layer
                        .transition(enter)
                        .transition_motion(ROLL_ENTER, ROLL_EXIT),
                ),
        );
    }

    // The minus and plus buttons (beUI's `StepperAction`), then the pill —
    // the paint order puts the pill over the button sliding under it.
    let dec = action_button::<S>(
        &stepper,
        ActionSide::Decrement,
        &cfg,
        &dec_key,
        t,
        reduce,
        cfg.labels.decrease.clone(),
    );
    let inc = action_button::<S>(
        &stepper,
        ActionSide::Increment,
        &cfg,
        &inc_key,
        t,
        reduce,
        cfg.labels.increase.clone(),
    );

    // The root fieldset: 216 × 48, the summary as its group name, disabled
    // gating the whole subtree (beUI's `<fieldset disabled>`).
    let mut root = el()
        .key(key)
        .role("group")
        .label(
            cfg.labels
                .render_summary(&aria_label, &format_value(current)),
        )
        .size(ROOT_W, ROOT_H)
        .child(dec)
        .child(inc)
        .child(pill);
    if cfg.disabled {
        root = root.disabled(true);
    }
    root
}

/// Which action a button drives (beUI's `direction: -1 | 1`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionSide {
    Decrement,
    Increment,
}

/// One action button (beUI's `StepperAction`): the 48 pt circle at its
/// home/hidden slot, the fading glyph, the press squash, the focus ring and
/// the two step paths — pointer presses never move focus, key activation
/// (Enter and Space through the port's `on_key`) re-focuses the other
/// button at an edge.
fn action_button<S: 'static>(
    stepper: &Stepper<S>,
    side: ActionSide,
    cfg: &AdaptiveStepper,
    key: &str,
    t: &BeuiTheme,
    reduce: bool,
    action_label: String,
) -> El {
    let (hidden, offset_lane, glyph_icon, glyph_blur, direction) = match side {
        ActionSide::Decrement => (
            stepper.current <= stepper.lo,
            &stepper.lanes.dec_x,
            &stepper.lanes.dec_icon,
            &stepper.lanes.dec_blur,
            -1.0,
        ),
        ActionSide::Increment => (
            stepper.current >= stepper.hi,
            &stepper.lanes.inc_x,
            &stepper.lanes.inc_icon,
            &stepper.lanes.inc_blur,
            1.0,
        ),
    };
    let disabled = cfg.disabled || hidden;

    // The glyph: the fade and blur ride their lanes (beUI's `motion.span`
    // with the 0.15 s ease-out), the glyph itself rebuilt from bars — no
    // font glyphs.
    let glyph = match side {
        ActionSide::Decrement => minus_glyph(key, t.text),
        ActionSide::Increment => plus_glyph(key, t.text),
    };
    let mut icon_box = el()
        .key(format!("{key}.icon"))
        .a11y_hidden()
        .size(GLYPH, GLYPH);
    icon_box = if reduce {
        icon_box.live_opacity(glyph_icon).live_blur(glyph_blur)
    } else {
        icon_box
            .live_opacity(glyph_icon.smooth_with(GLYPH_FADE))
            .live_blur(glyph_blur.smooth_with(GLYPH_FADE))
    };
    let icon_box = icon_box.child(glyph);

    // The button: laid out at the fieldset's origin, presented entirely
    // through the offset lane (home or the under-the-pill slot — one lane
    // owns the whole x, so the painted rect never double-counts).
    let mut button = el()
        .key(key.to_string())
        .role("button")
        .label(action_label)
        .absolute(0.0, 0.0)
        .size(ITEM, ITEM)
        .radius(RADIUS)
        .center()
        .focus_visible_within_ring(2.0, 0.0, t.text_secondary)
        .child(icon_box);
    button = if reduce {
        button.live_offset(offset_lane)
    } else {
        button.live_offset(offset_lane.smooth_with(STEPPER_LIQUID))
    };

    // The state gates: hidden disables and unnames the button (beUI's
    // `aria-hidden` + `tabIndex -1` + the disabled fieldset's rules); the
    // caller's disabled washes it to 50 %.
    let mut button = if disabled {
        button.disabled(true).focusable(false)
    } else {
        button.focusable(true)
    };
    if cfg.disabled {
        button = button.opacity(0.5);
    } else if !hidden && !reduce {
        // beUI's `whileTap { scale: 0.94 }` on `SPRING_PRESS` — skipped
        // when reduced, disabled or hidden.
        button = button
            .hover_fill(t.hover)
            .press_scale(PRESS_SQUASH)
            .press_motion(SPRING_PRESS, SPRING_PRESS);
    }

    // The two step paths: the pointer press never moves focus (beUI's
    // `event.detail !== 0`), the key activation restores it at an edge.
    let pointer = stepper.clone();
    let button = button.on_press(move |s: &mut S, tx: &mut Tx| {
        pointer.step(s, direction, false, tx);
    });
    let keyboard = stepper.clone();
    button.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        // beUI's keyboard activation: Enter and Space step with the edge
        // hand-off (Rune's Space arrives as `Key::Text(" ")`); everything
        // else falls through.
        let activates = match &ev.key {
            Key::Enter => true,
            Key::Text(t) => t == " ",
            _ => false,
        };
        if !activates || ev.mods != Mods::NONE {
            return false;
        }
        keyboard.step(s, direction, true, tx);
        true
    })
}

/// lucide `Minus`: one rounded bar.
fn minus_glyph(key: &str, tone: rune::Color) -> El {
    el().key(format!("{key}.minus")).child(
        el().key(format!("{key}.minus-bar"))
            .absolute((GLYPH - GLYPH_LEN) / 2.0, (GLYPH - GLYPH_STROKE) / 2.0)
            .size(GLYPH_LEN, GLYPH_STROKE)
            .radius(GLYPH_STROKE / 2.0)
            .fill(tone),
    )
}

/// lucide `Plus`: two rounded bars crossed.
fn plus_glyph(key: &str, tone: rune::Color) -> El {
    el().key(format!("{key}.plus"))
        .child(
            el().key(format!("{key}.plus-h"))
                .absolute((GLYPH - GLYPH_LEN) / 2.0, (GLYPH - GLYPH_STROKE) / 2.0)
                .size(GLYPH_LEN, GLYPH_STROKE)
                .radius(GLYPH_STROKE / 2.0)
                .fill(tone),
        )
        .child(
            el().key(format!("{key}.plus-v"))
                .absolute((GLYPH - GLYPH_STROKE) / 2.0, (GLYPH - GLYPH_LEN) / 2.0)
                .size(GLYPH_STROKE, GLYPH_LEN)
                .radius(GLYPH_STROKE / 2.0)
                .fill(tone),
        )
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime, col};

    use super::*;
    use crate::theme::theme;

    struct S {
        store: AdaptiveStepperState,
        value: f32,
        changes: Vec<f32>,
        min: f32,
        max: f32,
        step: f32,
        disabled: bool,
        reduce: bool,
    }

    impl Default for S {
        fn default() -> S {
            S {
                store: AdaptiveStepperState::new(),
                value: 2.0,
                changes: Vec::new(),
                min: 0.0,
                max: 3.0,
                step: 1.0,
                disabled: false,
                reduce: false,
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
            .child(adaptive_stepper(
                &s.store,
                AdaptiveStepper::new()
                    .value(s.value)
                    .min(s.min)
                    .max(s.max)
                    .step(s.step)
                    .disabled(s.disabled)
                    .reduce_motion(s.reduce)
                    .label("Guests"),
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

    /// The window point over the fieldset's local x (the root is the
    /// centred 216 pt child).
    fn at(rt: &Runtime<S>, local_x: f32) -> (f32, f32) {
        let (cx, cy) = rt.find("stepper").unwrap();
        (cx - ROOT_W / 2.0 + local_x, cy)
    }

    /// The fieldset's left edge in window points (the centring offset).
    fn left(rt: &Runtime<S>) -> f32 {
        let (cx, _) = rt.find("stepper").unwrap();
        cx - ROOT_W / 2.0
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
    fn renders_the_pills_buttons_and_value_at_the_geometry() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 200.0), env());
        rt.frame(0.0);

        // The root: the group with beUI's summary as its name.
        let root = info(&rt, "stepper");
        assert_eq!(root.role, "group", "the fieldset carries the group role");
        assert_eq!(
            root.label.as_deref(),
            Some("Guests. Current value: 2"),
            "the summary read"
        );

        // Value 2 of 0..3: both buttons visible at their home slots, the
        // pill mid-fieldset (x 64, w 88).
        let dec = rect(&rt, "stepper.dec");
        assert!((dec[0] - left(&rt) - DEC_HOME).abs() < 0.5, "minus home");
        assert_eq!(dec[2], ITEM, "the button is a 48 pt circle");
        let inc = rect(&rt, "stepper.inc");
        assert!((inc[0] - left(&rt) - INC_HOME).abs() < 0.5, "plus home");
        let pill = rect(&rt, "stepper.value");
        assert!(
            (pill[0] - left(&rt) - VALUE_X_EDGE).abs() < 0.5 && (pill[2] - VALUE_W_MID).abs() < 0.5,
            "the pill presents 64 + 88: {} + {}",
            pill[0] - left(&rt),
            pill[2]
        );
        assert_eq!(info(&rt, "stepper.dec").role, "button", "button roles");
        assert_eq!(
            info(&rt, "stepper.dec").label.as_deref(),
            Some("Decrease value"),
            "beUI's decrease name"
        );
        assert_eq!(
            info(&rt, "stepper.inc").label.as_deref(),
            Some("Increase value"),
            "beUI's increase name"
        );

        // The value read: a polite status whose label is the formatted
        // value (beUI's `output` + sr-only valueText), the number centred
        // in the presented pill.
        let value = info(&rt, "stepper.value");
        assert_eq!(value.role, "status", "the pill reads as the value output");
        assert_eq!(value.label.as_deref(), Some("2"), "the formatted read");
        let roll = rect(&rt, "stepper.roll.2");
        assert!(
            (roll[0] + roll[2] / 2.0 - (left(&rt) + VALUE_X_EDGE + VALUE_W_MID / 2.0)).abs() < 0.5,
            "the number centres in the presented pill"
        );
    }

    #[test]
    fn a_press_steps_and_the_pill_glides_into_the_freed_slot() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 200.0), env());
        rt.frame(0.0);

        // A press on the plus steps to the top: the value routes to the
        // caller once.
        let (x, y) = at(&rt, INC_HOME + ITEM / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 3.0, "the press stepped to max");
        assert_eq!(rt.state.changes, [3.0], "one change");

        // The morph: the pill stretches across the freed slot and the plus
        // slides under it.
        settle(&mut rt);
        let pill = rect(&rt, "stepper.value");
        assert!(
            (pill[0] - left(&rt) - VALUE_X_EDGE).abs() < 0.5
                && (pill[0] + pill[2] - left(&rt) - VALUE_W_FULL).abs() < 0.5,
            "the pill presents 64 .. 216 at max"
        );
        let inc = rect(&rt, "stepper.inc");
        assert!(
            (inc[0] - left(&rt) - INC_HIDDEN).abs() < 0.5,
            "the plus slid under the pill"
        );
        let glyph = info(&rt, "stepper.inc.icon");
        assert!(
            glyph.opacity < 0.05,
            "the glyph faded out ({})",
            glyph.opacity
        );

        // The hidden button takes no press and no focus.
        let (x, y) = at(&rt, INC_HIDDEN + ITEM / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.state.changes.len(), 1, "the hidden press did nothing");
        assert!(
            rt.try_focus_by_role("button", "Increase value").is_err(),
            "the hidden plus refuses focus"
        );
    }

    #[test]
    fn keyboard_steps_hand_the_focus_across_at_the_edges() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 200.0), env());
        rt.frame(0.0);

        // Space on the focused plus steps with the hand-off: the step lands
        // on the top edge, so the minus re-focuses (beUI's restoreFocus).
        rt.try_focus_by_role("button", "Increase value")
            .expect("the plus focuses by its name");
        key(&mut rt, Key::Text(" ".to_string()));
        assert_eq!(rt.state.value, 3.0, "Space stepped");
        assert_eq!(rt.state.changes, [3.0], "one change — no double fire");
        assert_eq!(
            rt.presented_focus_key(),
            Some("stepper.dec"),
            "the focus handed to the minus"
        );

        // Enter on the minus walks back down and hands the focus back.
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.value, 2.0, "Enter stepped down");
        assert_eq!(
            rt.presented_focus_key(),
            Some("stepper.dec"),
            "mid-range steps keep the focus"
        );
        key(&mut rt, Key::Enter);
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.value, 0.0, "the walk reached the floor");
        assert_eq!(
            rt.presented_focus_key(),
            Some("stepper.inc"),
            "the bottom edge hands the focus to the plus"
        );

        // Other keys fall through.
        rt.key(KeyEvent {
            key: Key::Left,
            mods: Mods::NONE,
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.changes.last(),
            Some(&0.0),
            "an arrow falls through"
        );
    }

    #[test]
    fn the_grid_walk_keeps_undivided_ranges_reachable() {
        let mut rt = Runtime::new(
            S {
                step: 2.0,
                max: 5.0,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);

        // Step 2 over 0..5: 2 → 4 (one press), 4 → 5 (the max clamps the
        // overshoot), then the guard stops at the top; down from 5 lands
        // on 4 (not 2).
        let (x, y) = at(&rt, INC_HOME + ITEM / 2.0);
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.value, 5.0, "two presses reach the max");
        assert_eq!(rt.state.changes, [4.0, 5.0], "the changed values only");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 5.0, "the guard stops at the top");
        assert_eq!(rt.state.changes.len(), 2, "the guard answered nothing");
        let (x, y) = at(&rt, DEC_HOME + ITEM / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 4.0, "down from max skips to the grid");
        assert_eq!(rt.state.changes, [4.0, 5.0, 4.0], "the walked steps");
    }

    #[test]
    fn a_collapsed_range_and_bad_steps_collapse_safely() {
        // min == max: one legal value, both buttons hidden, the pill spans
        // the whole fieldset.
        let mut rt = Runtime::new(
            S {
                min: 4.0,
                max: 4.0,
                value: 4.0,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);
        let pill = rect(&rt, "stepper.value");
        assert!(
            (pill[2] - VALUE_W_FULL).abs() < 0.5,
            "the pill spans the fieldset"
        );
        assert!(
            rt.try_focus_by_role("button", "Increase value").is_err()
                && rt.try_focus_by_role("button", "Decrease value").is_err(),
            "both buttons hide"
        );
        let (x, y) = at(&rt, 24.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.changes.is_empty(), "nothing to step");

        // A non-positive step falls back to 1, an inverted max collapses
        // onto the min.
        let mut rt = Runtime::new(
            S {
                max: -3.0,
                step: 0.0,
                value: -3.0,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);
        let (x, y) = at(&rt, INC_HOME + ITEM / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state.changes.is_empty(),
            "the collapsed range never steps"
        );
    }

    #[test]
    fn disabled_freezes_the_stepper() {
        let mut rt = Runtime::new(
            S {
                disabled: true,
                ..S::default()
            },
            view,
            (400.0, 200.0),
            env(),
        );
        rt.frame(0.0);

        // The buttons wash to 50 % and take no press, no focus (beUI's
        // `<fieldset disabled>` + `opacity-50`).
        assert!(
            (info(&rt, "stepper.dec").opacity - 0.5).abs() < 0.01,
            "the minus washes"
        );
        assert!(
            (info(&rt, "stepper.inc").opacity - 0.5).abs() < 0.01,
            "the plus washes"
        );
        assert!(
            rt.try_focus_by_role("button", "Increase value").is_err(),
            "the disabled plus refuses focus"
        );
        let (x, y) = at(&rt, INC_HOME + ITEM / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.changes.is_empty(), "the press did nothing");
    }

    #[test]
    fn reduce_motion_lands_the_morphs_at_once() {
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

        // beUI's raw `target`: the step's geometry lands the frame the
        // value commits — the pill's width jumps with no glide.
        let (x, y) = at(&rt, INC_HOME + ITEM / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 1.0, "the value still committed");
        let pill = rect(&rt, "stepper.value");
        assert!(
            (pill[2] - VALUE_W_MID).abs() < 0.5,
            "the presented width landed at once: {}",
            pill[2]
        );

        // And the press squash never arms (beUI's `whileTap` skipped).
        rt.pointer_down(x, y);
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        let held = info(&rt, "stepper.inc").scale;
        assert!((held - 1.0).abs() < 0.01, "no squash while held ({held})");
        rt.pointer_up(x, y);
    }

    #[test]
    fn next_stepper_step_walks_the_verbatim_guards() {
        // The ±1e-10 guards keep on-grid values from walking half a step.
        assert_eq!(next_stepper_step(2.0, 1.0, 0.0, 10.0, 1.0), 3.0);
        assert_eq!(next_stepper_step(2.0, -1.0, 0.0, 10.0, 1.0), 1.0);
        // A range the step does not divide stays reachable from both ends.
        assert_eq!(next_stepper_step(4.0, 1.0, 0.0, 5.0, 2.0), 5.0);
        assert_eq!(next_stepper_step(5.0, -1.0, 0.0, 5.0, 2.0), 4.0);
        // The edges clamp.
        assert_eq!(next_stepper_step(10.0, 1.0, 0.0, 10.0, 1.0), 10.0);
        assert_eq!(next_stepper_step(0.0, -1.0, 0.0, 10.0, 1.0), 0.0);
        // The float-noise case keeps its grid (0.3 by 0.1).
        assert!(
            (next_stepper_step(0.2, 1.0, 0.0, 0.3, 0.1) - 0.3).abs() < 1e-6,
            "the walk rides the toFixed round trip"
        );
        // Fractional steps land on the grid, not on float noise.
        assert!((next_stepper_step(0.0, 1.0, 0.0, 1.0, 0.3) - 0.3).abs() < 1e-6);
        assert!((next_stepper_step(0.3, -1.0, 0.0, 1.0, 0.3) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn format_value_reads_the_cleaned_number() {
        assert_eq!(format_value(2.0), "2");
        assert_eq!(format_value(-3.0), "-3");
        assert_eq!(format_value(2.5), "2.5");
        assert_eq!(format_value(0.1 + 0.2), "0.3", "the round trip trims noise");
        assert_eq!(format_value(f32::NAN), "0", "a NaN read collapses onto 0");
    }
}
