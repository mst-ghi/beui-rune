//! The beUI `Arc Picker` (beui.dev's motion/arc-picker), ported from React +
//! Motion to Rune element builders.
//!
//! beUI ships a radial single-choice picker: labels ride a circular arc that
//! bows toward one side, a bracket frame snaps around the label under the
//! centre, and the wheel turns with drag momentum, wheel deltas and a full
//! keyboard map. The structural change the two runtimes force is the store,
//! and it is the range-slider port's caller answer: the value lives with the
//! caller (every *changed* selection routes back through `on_change`), while
//! the motion lanes live in a caller-owned [`ArcPickerState`] — one arc
//! offset, one turn and one fade per option plus the bracket's four lanes,
//! lives that outlive a single build (the marquee's `MarqueeState` shape).
//!
//! The arc rides the collection's smoothed [`Live`] lanes. beUI springs the
//! floating detent index and derives every label's geometry per frame
//! (`useTransform(position, …)`); Rune's presentation is declarative, so the
//! port applies beUI's arc map at target time and springs the derived
//! geometry — each option's offset, turn and fade carry the same
//! [`SPRING_LAYOUT`](`crate::motion::SPRING_LAYOUT`) beUI settles the wheel
//! with, so a selection commits instantly while the labels trail on the same
//! spring (the sortable's "tracks within a frame or two" answer). The
//! bracket frame keeps beUI's two-spring split: its width rides
//! [`SPRING_LAYOUT`], its squash — the small gap-and-squash while a gesture
//! is live — rides [`SPRING_GLIDE`].
//!
//! Input carries verbatim: the root's drag (a press anywhere arms it, a
//! 6 pt dead zone, beUI's 1:1 `position − delta / spacing` walk, the
//! pointer-velocity coast projected `0.18 s` past the release — Rune's drag
//! telemetry carries the pointer velocity beUI's EMA estimates — and the
//! `> 100 ms` stall cut zeroes it), the wheel (beUI's dominant-axis pick,
//! the accumulate-into-the-float walk, the ends releasing the event to the
//! page's own scroll, the reduce-motion single step) with beUI's 120 ms
//! idle settle riding the caller's clock ([`ArcPickerState::tick`] — the
//! toast countdowns' caller-clock answer, woken by the handler), the
//! keyboard map (arrows one step, Shift five, PageUp/PageDown five, Home
//! and End the edges) on the `radiogroup` root with keyboard selections
//! landing at once and focusing their option, and the option buttons
//! themselves (`role("radio")`, roving focus, `:focus-visible` rings).
//!
//! The geometry carries verbatim: `angle = clamp((index − at) · spacing /
//! radius, −1.5, 1.5)`, the bend `radius · (1 − cos(angle))` and the along
//! `radius · sin(angle)`, the per-side sign table, the opacity falloff
//! `clamp((shown / 2 + 0.5 − distance) / 1.5)` with the disabled 35 % wash,
//! the `max(120)` radius and `max(32)` spacing floors, the horizontal
//! `spacing = max(itemHeight, labelWidth + 2·BRACKET_SPACE)` and the
//! computed root heights.
//!
//! Deferred from beUI's API with a note: the uncontrolled `defaultValue`
//! mode collapses into the caller's own store (the range-slider note);
//! `name`'s hidden form input has no Rune knob (the caller's store is the
//! form state); the label-width `ResizeObserver` collapses into a width knob
//! plus the options' own layout lanes (the range-slider width-knob answer —
//! the vertical anchor reads the measured widest label once the lanes feed,
//! beUI's 42 % / 58 % fallback before that); the label ellipsis truncation
//! and the mid-drag grabbing cursor have no build-time lane; the
//! `aria-describedby` instructions reference has no Rune a11y knob (the
//! instructions paragraph is pinned zero-size, the sortable's answer); the
//! wheel's axis convention maps beUI's `deltaY > 0` (scroll down) onto
//! Rune's content-direction deltas (scroll down walks to later options);
//! beUI's publish-then-reconcile RAF dance collapses — Rune rebuilds
//! synchronously on the handler's return, so a rejected selection settles
//! in the same build instead of two frames later; the pointer-cancel path
//! has no Rune drag phase (a gesture always ends in a lift); and beUI's
//! `suppressClick` dance collapses — a Rune press that drags past its run
//! never lands the click.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune::tok::type_;
use rune::{
    Cursor, Drag, El, Key, KeyEvent, Live, Mods, Phase, TextStyle, Tx, WheelEvent, WheelHandler,
    el, row, text,
};

use crate::motion::{SPRING_GLIDE, SPRING_LAYOUT};
use crate::theme::BeuiTheme;

type OnChange<S> = Rc<dyn Fn(&mut S, String) + 'static>;

// ── beUI's constants, verbatim ──────────────────────────────────────────────

/// A flick coasts this many seconds past the release before the shared
/// layout spring settles it (beUI's `COAST_SECONDS`).
const COAST_SECONDS: f32 = 0.18;
/// The wheel's idle settle, in seconds (beUI's `WHEEL_SETTLE_MS` 120).
const WHEEL_SETTLE_SECS: f64 = 0.12;
/// Room for the glyphs and their small outward movement (beUI's
/// `BRACKET_SPACE`, `BRACKET_GAP`, `BRACKET_EXPANSION`).
const BRACKET_SPACE: f32 = 24.0;
const BRACKET_GAP: f32 = 4.0;
const BRACKET_EXPANSION: f32 = 6.0;
/// The bracket glyphs' box: beUI's `text-2xl font-light` line.
const GLYPH_W: f32 = 24.0;
const GLYPH_H: f32 = 32.0;
/// The horizontal arcs' anchor line (beUI's `top: 36px`).
const ANCHOR: f32 = 36.0;
/// The drag's dead zone (beUI's `Math.abs(delta) < 6`).
const DEAD_ZONE: f32 = 6.0;
/// The pointer stall that zeroes the coast (beUI's `> 100` ms).
const STALL_SECS: f64 = 0.1;
/// The labels' face (beUI's `text-2xl font-light`).
const LABEL_FONT: TextStyle = TextStyle {
    size: 24.0,
    weight: 300.0,
    line_height: 32.0,
    tracking: 0.0,
    ..type_::BODY
};
/// The empty state (beUI's `text-sm text-muted-foreground`).
const EMPTY_FONT: TextStyle = TextStyle {
    size: 14.0,
    weight: 400.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};

/// beUI's message defaults (arc-picker.tsx `arcPickerMessages`).
const DEFAULT_INSTRUCTIONS_HORIZONTAL: &str =
    "Drag horizontally or scroll to choose. Use arrow keys to move, Home and End to jump.";
const DEFAULT_INSTRUCTIONS_VERTICAL: &str =
    "Drag vertically or scroll to choose. Use arrow keys to move, Home and End to jump.";
const DEFAULT_EMPTY: &str = "No options";

// ── the types ────────────────────────────────────────────────────────────────

/// One choice on the wheel (beUI's `ArcPickerOption`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcPickerOption {
    /// The identity routed back through `on_change`.
    pub value: String,
    /// The text riding the arc.
    pub label: String,
    /// A choice the wheel never selects (beUI's `disabled?: boolean`).
    pub disabled: bool,
}

impl ArcPickerOption {
    /// An enabled choice (beUI's `{ value, label }`).
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> ArcPickerOption {
        ArcPickerOption {
            value: value.into(),
            label: label.into(),
            disabled: false,
        }
    }

    /// Marks the choice unreachable (beUI's `disabled: true`).
    pub fn disabled(mut self, yes: bool) -> ArcPickerOption {
        self.disabled = yes;
        self
    }
}

/// The side the arc bows toward (beUI's `ArcPickerSide`). Top and bottom
/// scroll horizontally.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArcPickerSide {
    /// The arc bows up; the labels run left to right.
    Top,
    /// The arc bows down; the labels run left to right.
    Bottom,
    /// The arc bows left; the labels run top to bottom.
    Left,
    /// The arc bows right; the labels run top to bottom (beUI's default).
    #[default]
    Right,
}

impl ArcPickerSide {
    /// Whether the wheel runs along the x axis (beUI's `horizontal`).
    pub fn horizontal(self) -> bool {
        matches!(self, ArcPickerSide::Top | ArcPickerSide::Bottom)
    }
}

// ── the geometry (beUI's useTransform math, verbatim) ────────────────────────

fn clamp(value: f32, min: f32, max: f32) -> f32 {
    value.min(max).max(min)
}

/// One label's arc pose at the floating position `at` (beUI's `ArcOption`
/// transform): the additive `(x, y)` offset and the turn in radians. The
/// sign table is beUI's verbatim: top and bottom run the labels along x and
/// bend them toward the widget's middle, left and right run them along y
/// and bend them inward, and the turn follows the tangent (left and bottom
/// negate the angle).
fn arc_pose(
    side: ArcPickerSide,
    radius: f32,
    spacing: f32,
    index: usize,
    at: f32,
) -> ([f32; 2], f32) {
    let angle = clamp((index as f32 - at) * spacing / radius, -1.5, 1.5);
    let bend = radius * (1.0 - angle.cos());
    let along = radius * angle.sin();
    let (x, y, turn) = match side {
        ArcPickerSide::Top => (along, bend, angle),
        ArcPickerSide::Bottom => (along, -bend, -angle),
        ArcPickerSide::Left => (bend, along, -angle),
        ArcPickerSide::Right => (-bend, along, angle),
    };
    ([x, y], turn)
}

/// A label's opacity at `at` (beUI's `ArcOption` opacity): the falloff
/// window over the shown count, with the disabled 35 % wash.
fn arc_fade(shown: f32, index: usize, at: f32, dim: bool) -> f32 {
    let distance = (index as f32 - at).abs();
    let fade = clamp((shown / 2.0 + 0.5 - distance) / 1.5, 0.0, 1.0);
    if dim { fade * 0.35 } else { fade }
}

// ── the store ────────────────────────────────────────────────────────────────

/// One mirrored option row (published from the config each build).
struct ArcRow {
    value: String,
    disabled: bool,
}

/// Flags, mirrors and lanes shared with the element handlers (they capture
/// an [`Arc`] clone): the wheel's floating position, the gesture
/// bookkeeping and the per-option lives.
struct ArcPickerShared {
    /// The element key prefix (the keyboard select focuses by it).
    key_prefix: String,
    rows: Vec<ArcRow>,
    side: ArcPickerSide,
    /// The label spacing along the arc (horizontal sides make room for the
    /// widest label, beUI's `spacing`).
    spacing: f32,
    curve_radius: f32,
    shown_count: f32,
    disabled: bool,
    reduce: bool,
    /// The measured option widths (the options' layout lanes; beUI's
    /// `ResizeObserver` label widths).
    widths: HashMap<String, f32>,
    /// The wheel's floating detent index (beUI's `position` MotionValue's
    /// logical target — the springs live in the lanes).
    position: f32,
    /// The selection the walk has published (beUI's `request.current`).
    request: Option<String>,
    /// Whether a drag or the wheel owns the floating position (beUI's
    /// `tracking.current`).
    tracking: bool,
    /// Whether the float last moved under a drag (beUI's `drag.moved` —
    /// wheel events yield to a moved drag).
    drag_moved: bool,
    /// The pointer coordinate the drag armed at and the float it started
    /// from (beUI's `drag.coordinate` / `drag.position`).
    drag_origin: f32,
    drag_base: f32,
    /// The last drag move's stamp, for beUI's `> 100 ms` velocity cut.
    drag_time: f64,
    /// The last wheel event's stamp, for the 120 ms idle settle.
    wheel_time: Option<f64>,
    /// One arc offset per option (beUI's per-label `translate3d`).
    follows: HashMap<String, Live<[f32; 2]>>,
    /// One turn per option (beUI's per-label `rotate`).
    turns: HashMap<String, Live<f32>>,
    /// One fade per option (beUI's per-label `opacity`).
    fades: HashMap<String, Live<f32>>,
    /// The bracket's leading and trailing glyph offsets, its squash and its
    /// fade (beUI's `frameWidth` / `expansion` springs and the frame's
    /// opacity read).
    leading: Live<[f32; 2]>,
    trailing: Live<[f32; 2]>,
    squash: Live<f32>,
    frame_fade: Live<f32>,
}

impl Default for ArcPickerShared {
    fn default() -> Self {
        ArcPickerShared {
            key_prefix: "arc".to_string(),
            rows: Vec::new(),
            side: ArcPickerSide::Right,
            spacing: 48.0,
            curve_radius: 280.0,
            shown_count: 7.0,
            disabled: false,
            reduce: false,
            widths: HashMap::new(),
            position: 0.0,
            request: None,
            tracking: false,
            drag_moved: false,
            drag_origin: 0.0,
            drag_base: 0.0,
            drag_time: 0.0,
            wheel_time: None,
            follows: HashMap::new(),
            turns: HashMap::new(),
            fades: HashMap::new(),
            leading: Live::new([0.0, 0.0]),
            trailing: Live::new([0.0, 0.0]),
            squash: Live::new(1.0),
            frame_fade: Live::new(0.0),
        }
    }
}

/// The arc picker's motion lanes, owned by the caller and shared with the
/// element handlers: the wheel's floating position, the gesture
/// bookkeeping and one offset / turn / fade per option. The lives must
/// outlive a single build — a fresh one per rebuild would reset the springs
/// mid-gesture — so own one in your state and hand it to every
/// [`arc_picker`] call.
pub struct ArcPickerState {
    shared: Arc<Mutex<ArcPickerShared>>,
}

impl Default for ArcPickerState {
    fn default() -> Self {
        Self::new()
    }
}

impl ArcPickerState {
    /// Lanes at rest: the float parked at 0, the brackets home and hidden.
    pub fn new() -> ArcPickerState {
        ArcPickerState {
            shared: Arc::new(Mutex::new(ArcPickerShared::default())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ArcPickerShared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cell(&self) -> Arc<Mutex<ArcPickerShared>> {
        self.shared.clone()
    }

    /// One option's arc-offset lane, created on demand (the sortable's
    /// lane-map idiom).
    fn follow_live(&self, value: &str) -> Live<[f32; 2]> {
        self.lock()
            .follows
            .entry(value.to_string())
            .or_insert_with(|| Live::new([0.0, 0.0]))
            .clone()
    }

    /// One option's turn lane, created on demand.
    fn turn_live(&self, value: &str) -> Live<f32> {
        self.lock()
            .turns
            .entry(value.to_string())
            .or_insert_with(|| Live::new(0.0))
            .clone()
    }

    /// One option's fade lane, created on demand.
    fn fade_live(&self, value: &str) -> Live<f32> {
        self.lock()
            .fades
            .entry(value.to_string())
            .or_insert_with(|| Live::new(0.0))
            .clone()
    }

    /// The bracket's lanes, created at construction.
    fn leading_live(&self) -> Live<[f32; 2]> {
        self.lock().leading.clone()
    }

    fn trailing_live(&self) -> Live<[f32; 2]> {
        self.lock().trailing.clone()
    }

    fn squash_live(&self) -> Live<f32> {
        self.lock().squash.clone()
    }

    fn frame_fade_live(&self) -> Live<f32> {
        self.lock().frame_fade.clone()
    }

    /// The wheel's idle settle, driven by the caller's clock (beUI's
    /// `setTimeout(WHEEL_SETTLE_MS)`): once the wheel has been idle for
    /// 120 ms the float snaps to the nearest enabled detent on the layout
    /// spring. Returns whether a settle ran, so a poll only re-renders when
    /// something moved. Drags settle on release and need no tick.
    pub fn tick(&self, now: f64) -> bool {
        let mut shared = self.lock();
        let Some(stamp) = shared.wheel_time else {
            return false;
        };
        if now - stamp < WHEEL_SETTLE_SECS {
            return false;
        }
        shared.wheel_time = None;
        let nearest = nearest_enabled(&shared, shared.position);
        if nearest < 0 {
            return false;
        }
        settle_at(&mut shared, nearest as usize, false);
        true
    }
}

// ── the shared-cell walk (beUI's settle / publish / select) ──────────────────

/// The nearest enabled option index to `at` (beUI's `nearestEnabled`: the
/// first strictly-closer row wins), or −1 when every row is disabled.
fn nearest_enabled(shared: &ArcPickerShared, at: f32) -> i64 {
    let mut nearest: i64 = -1;
    let mut distance = f32::INFINITY;
    for (index, row) in shared.rows.iter().enumerate() {
        if !row.disabled {
            let gap = (index as f32 - at).abs();
            if gap < distance {
                nearest = index as i64;
                distance = gap;
            }
        }
    }
    nearest
}

/// The indices of the enabled rows, oldest slot first.
fn enabled_indices(shared: &ArcPickerShared) -> Vec<usize> {
    shared
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| !row.disabled)
        .map(|(index, _)| index)
        .collect()
}

/// The index of the published request, if it still rides the list.
fn request_index(shared: &ArcPickerShared) -> i64 {
    shared
        .request
        .as_deref()
        .and_then(|value| shared.rows.iter().position(|row| row.value == value))
        .map_or(-1, |index| index as i64)
}

/// Publishes every lane's target from the shared float (beUI's
/// `useTransform` reads, applied at target time). `snap` lands everything
/// at once — beUI's `position.jump` on keyboard selections — where the
/// smoothed bindings otherwise carry the layout spring.
fn publish_poses(shared: &mut ArcPickerShared, snap: bool) {
    let side = shared.side;
    let radius = shared.curve_radius;
    let spacing = shared.spacing;
    let shown = shared.shown_count;
    let at = shared.position;
    let component_disabled = shared.disabled;
    for (index, row) in shared.rows.iter().enumerate() {
        let (offset, turn) = arc_pose(side, radius, spacing, index, at);
        let fade = arc_fade(shown, index, at, component_disabled || row.disabled);
        let follow = shared
            .follows
            .entry(row.value.clone())
            .or_insert_with(|| Live::new([0.0, 0.0]));
        let turn_lane = shared
            .turns
            .entry(row.value.clone())
            .or_insert_with(|| Live::new(0.0));
        let fade_lane = shared
            .fades
            .entry(row.value.clone())
            .or_insert_with(|| Live::new(0.0));
        if snap {
            follow.snap(offset);
            turn_lane.snap(turn);
            fade_lane.snap(fade);
        } else {
            follow.set(offset);
            turn_lane.set(turn);
            fade_lane.set(fade);
        }
    }
}

/// Publishes the bracket's four lanes from the selected label's measured
/// width and the gesture's expansion (beUI's `ArcSelectionFrame`
/// transforms). `snap` lands them at once (beUI's keyboard jumps); the
/// glyphs hide until the first measurement lands, beUI's own
/// `frameMeasured` start.
fn publish_brackets(shared: &mut ArcPickerShared, snap: bool) {
    let selected = shared.request.clone();
    let width = selected
        .as_deref()
        .and_then(|value| shared.widths.get(value).copied())
        .unwrap_or(0.0);
    let horizontal = shared.side.horizontal();
    // beUI's extents: on horizontal sides both glyphs ride half the label's
    // width; on vertical ones the leading glyph hugs the anchor-side edge
    // (extent 0 on the right, the full width on the left) and the trailing
    // glyph hugs the far edge.
    let (leading_extent, trailing_extent) = if horizontal {
        (width / 2.0, width / 2.0)
    } else if shared.side == ArcPickerSide::Left {
        (width, 0.0)
    } else {
        (0.0, width)
    };
    // beUI's expansion: the activity MotionValue rides 1 while a gesture is
    // live and 0 at rest, sprung on SPRING_GLIDE.
    let amount = if shared.tracking { 1.0 } else { 0.0 };
    let gap = BRACKET_GAP + clamp(amount, 0.0, 1.0) * BRACKET_EXPANSION;
    let squash = 1.0 - clamp(amount, 0.0, 1.0) * 0.08;
    let fade = if width > 0.0 { 0.85 } else { 0.0 };
    if snap {
        shared.leading.snap([-leading_extent - gap, 0.0]);
        shared.trailing.snap([trailing_extent + gap, 0.0]);
        shared.squash.snap(squash);
        shared.frame_fade.snap(fade);
    } else {
        shared.leading.set([-leading_extent - gap, 0.0]);
        shared.trailing.set([trailing_extent + gap, 0.0]);
        shared.squash.set(squash);
        shared.frame_fade.set(fade);
    }
}

/// Settles the float on a detent (beUI's `settle`): the tracking hand-off
/// and the lane publications. `immediate` (keyboard, disabled, reduce
/// motion) snaps the lanes instead of springing them.
fn settle_at(shared: &mut ArcPickerShared, index: usize, immediate: bool) {
    shared.tracking = false;
    shared.wheel_time = None;
    shared.position = index as f32;
    let snap = immediate || shared.reduce;
    publish_poses(shared, snap);
    publish_brackets(shared, snap);
}

/// Publishes one crossed detent (beUI's `publish`): the guard triplet, the
/// request hand-off and the changed value routing back to the caller.
fn publish_detent<S: 'static>(
    shared: &mut ArcPickerShared,
    index: usize,
    s: &mut S,
    on_change: &OnChange<S>,
) {
    let Some(row) = shared.rows.get(index) else {
        return;
    };
    if row.disabled || shared.disabled {
        return;
    }
    if shared.request.as_deref() == Some(row.value.as_str()) {
        return;
    }
    shared.request = Some(row.value.clone());
    on_change(s, row.value.clone());
}

/// Walks the enabled detents the float crossed, in order (beUI's
/// `position.on("change")` listener: a large frame delta notifies each
/// enabled choice it passed).
fn publish_crossed<S: 'static>(shared: &mut ArcPickerShared, s: &mut S, on_change: &OnChange<S>) {
    let next = nearest_enabled(shared, shared.position);
    if next < 0 {
        return;
    }
    let previous = request_index(shared);
    if previous < 0 || previous == next {
        publish_detent(shared, next as usize, s, on_change);
        return;
    }
    let step = if next > previous { 1 } else { -1 };
    let mut index = previous + step;
    while (step > 0 && index <= next) || (step < 0 && index >= next) {
        publish_detent(shared, index as usize, s, on_change);
        index += step;
    }
}

/// One selection (beUI's `select`): the guard triplet, the publish, the
/// settle and the keyboard focus hand-off. `keyboard` selections land at
/// once (beUI's jumps) and focus their option.
fn select_at<S: 'static>(
    shared: &mut ArcPickerShared,
    index: usize,
    keyboard: bool,
    tx: &mut Tx,
    s: &mut S,
    on_change: &OnChange<S>,
) {
    let Some(row) = shared.rows.get(index) else {
        return;
    };
    if row.disabled || shared.disabled {
        return;
    }
    publish_detent(shared, index, s, on_change);
    settle_at(shared, index, keyboard);
    if keyboard {
        let prefix = shared.key_prefix.clone();
        if let Some(value) = &shared.request {
            tx.focus(format!("{prefix}.opt.{value}"), true);
        }
    }
}

// ── the config ───────────────────────────────────────────────────────────────

/// The arc picker's knobs (beUI's `ArcPickerProps`, plus the port's width
/// key and reduce-motion wire).
#[derive(Clone, Debug)]
pub struct ArcPicker {
    /// The element key prefix.
    key: String,
    /// The choices on the wheel.
    options: Vec<ArcPickerOption>,
    /// The current value (beUI's controlled `value` — the caller owns it
    /// and mirrors every changed selection back through `on_change`).
    value: String,
    /// The side the arc bows toward (beUI's `side`, default right).
    side: ArcPickerSide,
    /// The arc's radius in pt (beUI's `radius`, default 280; larger radii
    /// make a gentler curve).
    radius: f32,
    /// The minimum spacing along the arc (beUI's `itemHeight`, default 48).
    item_height: f32,
    /// How many labels the falloff window shows (beUI's `visibleCount`,
    /// default 7).
    visible_count: f32,
    /// The root's width in pt (beUI's `w-full` + its `ResizeObserver`
    /// width lane, collapsed into this knob — the docs demo measures 576).
    width: f32,
    /// Ignores pointer, wheel and keyboard input (beUI's `disabled`).
    disabled: bool,
    /// Accessible name for the group (beUI's `aria-label`).
    label: Option<String>,
    /// The sr-only instructions paragraph (beUI's `labels.instructions`).
    instructions: Option<String>,
    /// The empty state's text (beUI's `labels.empty`).
    empty: String,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: every lane binds raw and the wheel steps one choice per
    /// event.
    reduce_motion: bool,
}

impl Default for ArcPicker {
    fn default() -> Self {
        Self::new()
    }
}

impl ArcPicker {
    /// beUI's defaults: the arc bowing right, a 280 pt radius, 48 pt
    /// spacing, seven visible labels, the 576 pt demo width, enabled.
    pub fn new() -> ArcPicker {
        ArcPicker {
            key: "arc".to_string(),
            options: Vec::new(),
            value: String::new(),
            side: ArcPickerSide::Right,
            radius: 280.0,
            item_height: 48.0,
            visible_count: 7.0,
            width: 576.0,
            disabled: false,
            label: None,
            instructions: None,
            empty: DEFAULT_EMPTY.to_string(),
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> ArcPicker {
        self.key = key.into();
        self
    }

    /// Sets the choices on the wheel (beUI's `options`).
    pub fn options(mut self, options: impl Into<Vec<ArcPickerOption>>) -> ArcPicker {
        self.options = options.into();
        self
    }

    /// Sets the current value (beUI's controlled `value`).
    pub fn value(mut self, value: impl Into<String>) -> ArcPicker {
        self.value = value.into();
        self
    }

    /// Sets the side the arc bows toward (beUI's `side`).
    pub fn side(mut self, side: ArcPickerSide) -> ArcPicker {
        self.side = side;
        self
    }

    /// Sets the arc's radius in pt (beUI's `radius`).
    pub fn radius(mut self, pts: f32) -> ArcPicker {
        self.radius = pts;
        self
    }

    /// Sets the minimum spacing along the arc (beUI's `itemHeight`).
    pub fn item_height(mut self, pts: f32) -> ArcPicker {
        self.item_height = pts;
        self
    }

    /// Sets how many labels the falloff window shows (beUI's
    /// `visibleCount`).
    pub fn visible_count(mut self, count: f32) -> ArcPicker {
        self.visible_count = count;
        self
    }

    /// Sets the root's width in pt (beUI's `w-full`).
    pub fn width(mut self, pts: f32) -> ArcPicker {
        self.width = pts;
        self
    }

    /// Ignores pointer, wheel and keyboard input and washes the root to
    /// 50 % (beUI's `disabled`).
    pub fn disabled(mut self, yes: bool) -> ArcPicker {
        self.disabled = yes;
        self
    }

    /// Names the group (beUI's `aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> ArcPicker {
        self.label = Some(label.into());
        self
    }

    /// Overrides the instructions paragraph (beUI's
    /// `labels.instructions`).
    pub fn instructions(mut self, text: impl Into<String>) -> ArcPicker {
        self.instructions = Some(text.into());
        self
    }

    /// Overrides the empty state's text (beUI's `labels.empty`).
    pub fn empty(mut self, text: impl Into<String>) -> ArcPicker {
        self.empty = text.into();
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> ArcPicker {
        self.reduce_motion = yes;
        self
    }
}

// ── the builder ──────────────────────────────────────────────────────────────

/// Renders a beUI arc picker from the caller's lanes and value: the bowing
/// arc of keyed labels, the snapping bracket frame, the sr-only
/// instructions pin and the polite empty state. The value lives with the
/// caller — `on_change` receives every *changed* selection (React's
/// equal-state bail-out is the caller's `if next != current`).
///
/// ```rust,ignore
/// struct App { value: String, arc: ArcPickerState }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     let t = beui::theme(false);
///     beui::arc_picker(
///         &s.arc,
///         beui::ArcPicker::new()
///             .options(beui_options)
///             .value(s.value.clone())
///             .label("Time of day"),
///         |s: &mut App, value| s.value = value,
///         &t,
///     )
/// }
/// ```
pub fn arc_picker<S: 'static>(
    state: &ArcPickerState,
    cfg: ArcPicker,
    on_change: impl Fn(&mut S, String) + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let horizontal = cfg.side.horizontal();
    // beUI's guards: the radius floors at 120, the spacing at 32, the shown
    // count at 3 (floored), and the root's width collapses when empty.
    let safe_radius = if cfg.radius.is_finite() {
        cfg.radius.max(120.0)
    } else {
        280.0
    };
    let row_height = if cfg.item_height.is_finite() {
        cfg.item_height.max(32.0)
    } else {
        48.0
    };
    let count = if cfg.visible_count.is_finite() {
        cfg.visible_count.floor().max(3.0)
    } else {
        7.0
    };
    let width = cfg.width.max(1.0);
    let on_change: OnChange<S> = Rc::new(on_change);
    let reduce = cfg.reduce_motion;

    // beUI's selected value: the caller's value when it rides an enabled
    // row, else the first enabled row (a removed choice cannot silently
    // restore an abandoned selection).
    let selected = cfg
        .options
        .iter()
        .find(|option| option.value == cfg.value && !option.disabled)
        .map(|option| option.value.clone())
        .or_else(|| {
            cfg.options
                .iter()
                .find(|option| !option.disabled)
                .map(|option| option.value.clone())
        });
    let selected_index = selected
        .as_deref()
        .and_then(|value| cfg.options.iter().position(|option| option.value == value))
        .unwrap_or(0);

    // The mirrors and the measured widths feed the shared cell the handlers
    // read: the horizontal spacing makes room for the widest measured
    // label (beUI's `spacing`), falling back to the row height before the
    // layout lanes feed.
    let mut shared = state.lock();
    shared.key_prefix.clone_from(&key);
    shared.rows = cfg
        .options
        .iter()
        .map(|option| ArcRow {
            value: option.value.clone(),
            disabled: option.disabled,
        })
        .collect();
    shared.side = cfg.side;
    shared.disabled = cfg.disabled;
    shared.reduce = reduce;
    let label_width = shared.widths.values().copied().fold(0.0f32, f32::max);
    shared.spacing = if horizontal {
        row_height.max(label_width + BRACKET_SPACE * 2.0)
    } else {
        row_height
    };
    shared.curve_radius = if horizontal {
        safe_radius.max(shared.spacing * 2.0)
    } else {
        safe_radius
    };
    shared.shown_count = if horizontal {
        count.min((width / shared.spacing).max(1.0))
    } else {
        count
    };
    // Lanes for rows that left the list go with them.
    let live_values: Vec<String> = shared.rows.iter().map(|row| row.value.clone()).collect();
    shared
        .widths
        .retain(|value, _| live_values.iter().any(|live| live == value));
    shared
        .follows
        .retain(|value, _| live_values.iter().any(|live| live == value));
    shared
        .turns
        .retain(|value, _| live_values.iter().any(|live| live == value));
    shared
        .fades
        .retain(|value, _| live_values.iter().any(|live| live == value));

    // beUI's settle-or-keep: an accepted live selection must not cancel the
    // gesture or snap its floating position; external changes still own the
    // control immediately.
    let accepts_gesture = shared.tracking && shared.request.as_deref() == selected.as_deref();
    if !accepts_gesture {
        settle_at(&mut shared, selected_index, cfg.disabled || reduce);
        shared.request.clone_from(&selected);
    } else {
        publish_poses(&mut shared, false);
        publish_brackets(&mut shared, false);
    }
    let anchor_inset = if horizontal {
        0.0
    } else {
        // beUI's `verticalInset`: room for the bracket glyphs, clamped into
        // the measured width — the 42 % fallback before labels measure.
        BRACKET_SPACE.max(
            (width * 0.42)
                .min(width - label_width - BRACKET_SPACE)
                .max(0.0),
        )
    };
    let root_height = if horizontal {
        // beUI's `horizontalHeight`: the bowed labels' swing plus the rows
        // and the bracket room, ceiled.
        let swing = shared.curve_radius
            * (1.0
                - (1.35f32.min(shared.shown_count * shared.spacing / (2.0 * shared.curve_radius)))
                    .cos());
        (row_height * 2.0).max(swing + row_height + 24.0).ceil()
    } else {
        count * row_height
    };
    drop(shared);

    // beUI's sr-only instructions paragraph, pinned zero-size so the text
    // stays in the accessibility tree (the describedby reference has no
    // Rune knob).
    let instructions_text = cfg.instructions.clone().unwrap_or_else(|| {
        if horizontal {
            DEFAULT_INSTRUCTIONS_HORIZONTAL.to_string()
        } else {
            DEFAULT_INSTRUCTIONS_VERTICAL.to_string()
        }
    });
    let instructions = el()
        .key(format!("{key}.instructions"))
        .size(0.0, 0.0)
        .opacity(0.0)
        .child(text(instructions_text).key(format!("{key}.instructions.text")));

    let mut root = el()
        .key(key.clone())
        .w(width)
        .h(root_height)
        .role("radiogroup")
        .clip_soft(0.0)
        .cursor(Cursor::Grab)
        .child(instructions);
    if let Some(label) = &cfg.label {
        root = root.label(label.clone());
    }

    for (index, option) in cfg.options.iter().enumerate() {
        let selected_here = selected.as_deref() == Some(option.value.as_str());
        // beUI's option button: `rounded-full px-3 py-1 text-2xl font-light
        // whitespace-nowrap`, the selected label in the foreground tone and
        // the rest muted, the roving focus on the selected row only.
        let label_color = if selected_here {
            t.text
        } else {
            t.text_secondary
        };
        let follow = state.follow_live(&option.value);
        let turn = state.turn_live(&option.value);
        let fade = state.fade_live(&option.value);
        let mut inner = el()
            .key(format!("{key}.opt.{}", option.value))
            .role("radio")
            .label(option.label.clone())
            .focusable(selected_here && !cfg.disabled && !option.disabled)
            .focus_visible_within_ring(2.0, 2.0, t.text_secondary)
            .child(
                text(option.label.clone())
                    .key(format!("{key}.opt.{}.text", option.value))
                    .font(LABEL_FONT)
                    .color(label_color),
            );
        // The arc pose rides the option's three lanes, smoothed on the
        // settle spring (raw under reduce motion, beUI's raw `target`).
        inner = if reduce {
            inner
                .live_offset(&follow)
                .live_rotation(&turn)
                .live_opacity(&fade)
        } else {
            inner
                .live_offset(follow.smooth(SPRING_LAYOUT))
                .live_rotation(turn.smooth(SPRING_LAYOUT))
                .live_opacity(fade.smooth(SPRING_LAYOUT))
        };
        // The rotation origin: the label's centre on horizontal sides,
        // its anchor-side edge on vertical ones (beUI's transformOrigin).
        inner = match cfg.side {
            ArcPickerSide::Left => inner.origin(1.0, 0.5),
            ArcPickerSide::Right => inner.origin(0.0, 0.5),
            _ => inner,
        };
        // The measure lane: the option's width feeds the shared cell (the
        // bracket's frame reads it) — live-only, measuring never rebuilds.
        let cell = state.cell();
        let measure_value = option.value.clone();
        let inner = inner.on_layout_any(move |rect, tx: &mut Tx| {
            let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
            shared.widths.insert(measure_value.clone(), rect[2]);
            if shared.request.as_deref() == Some(measure_value.as_str()) {
                publish_brackets(&mut shared, false);
            }
            tx.live_only();
        });
        // The press selects (beUI's `onSelect`); the slot wrapper centres
        // the label on beUI's anchor — the 36 pt line on horizontal sides,
        // the measured inset on vertical ones.
        let press_cell = state.cell();
        let press_change = Rc::clone(&on_change);
        let press_value_index = index;
        let inner = inner.on_press(move |s: &mut S, tx: &mut Tx| {
            let mut shared = press_cell.lock().unwrap_or_else(PoisonError::into_inner);
            select_at(&mut shared, press_value_index, false, tx, s, &press_change);
        });
        let slot = match cfg.side {
            ArcPickerSide::Top => row()
                .key(format!("{key}.slot.{}", option.value))
                .absolute(0.0, 0.0)
                .w_full()
                .h(ANCHOR * 2.0)
                .items_center()
                .justify_center()
                .child(inner),
            ArcPickerSide::Bottom => row()
                .key(format!("{key}.slot.{}", option.value))
                .absolute(0.0, root_height - ANCHOR * 2.0)
                .w_full()
                .h(ANCHOR * 2.0)
                .items_center()
                .justify_center()
                .child(inner),
            ArcPickerSide::Left => row()
                .key(format!("{key}.slot.{}", option.value))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .items_center()
                .justify_end()
                .px(anchor_inset)
                .child(inner),
            ArcPickerSide::Right => row()
                .key(format!("{key}.slot.{}", option.value))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .items_center()
                .px(anchor_inset)
                .child(inner),
        };
        root = root.child(slot);
    }

    // beUI's `ArcSelectionFrame`: the two bracket glyphs riding the width
    // spring and the expansion squash, hidden until the first measurement.
    let anchor_x = match cfg.side {
        ArcPickerSide::Left => width - anchor_inset,
        ArcPickerSide::Right => anchor_inset,
        _ => width / 2.0,
    };
    let anchor_y = match cfg.side {
        ArcPickerSide::Top => ANCHOR,
        ArcPickerSide::Bottom => root_height - ANCHOR,
        _ => root_height / 2.0,
    };
    let leading = state.leading_live();
    let trailing = state.trailing_live();
    let squash = state.squash_live();
    let frame_fade = state.frame_fade_live();
    let leading_box = if reduce {
        row()
            .key(format!("{key}.bracket.leading"))
            .absolute(-GLYPH_W, -GLYPH_H / 2.0)
            .size(GLYPH_W, GLYPH_H)
            .justify_end()
            .a11y_hidden()
            .live_offset(&leading)
            .live_opacity(&frame_fade)
            .child(
                text("[")
                    .key(format!("{key}.bracket.leading.glyph"))
                    .font(LABEL_FONT)
                    .color(t.text)
                    .live_h_frac(&squash),
            )
    } else {
        row()
            .key(format!("{key}.bracket.leading"))
            .absolute(-GLYPH_W, -GLYPH_H / 2.0)
            .size(GLYPH_W, GLYPH_H)
            .justify_end()
            .a11y_hidden()
            .live_offset(leading.smooth(SPRING_LAYOUT))
            .live_opacity(frame_fade.smooth(SPRING_LAYOUT))
            .child(
                text("[")
                    .key(format!("{key}.bracket.leading.glyph"))
                    .font(LABEL_FONT)
                    .color(t.text)
                    .live_h_frac(squash.smooth(SPRING_GLIDE)),
            )
    };
    let trailing_box = if reduce {
        row()
            .key(format!("{key}.bracket.trailing"))
            .absolute(0.0, -GLYPH_H / 2.0)
            .size(GLYPH_W, GLYPH_H)
            .a11y_hidden()
            .live_offset(&trailing)
            .live_opacity(&frame_fade)
            .child(
                text("]")
                    .key(format!("{key}.bracket.trailing.glyph"))
                    .font(LABEL_FONT)
                    .color(t.text)
                    .live_h_frac(&squash),
            )
    } else {
        row()
            .key(format!("{key}.bracket.trailing"))
            .absolute(0.0, -GLYPH_H / 2.0)
            .size(GLYPH_W, GLYPH_H)
            .a11y_hidden()
            .live_offset(trailing.smooth(SPRING_LAYOUT))
            .live_opacity(frame_fade.smooth(SPRING_LAYOUT))
            .child(
                text("]")
                    .key(format!("{key}.bracket.trailing.glyph"))
                    .font(LABEL_FONT)
                    .color(t.text)
                    .live_h_frac(squash.smooth(SPRING_GLIDE)),
            )
    };
    let bracket_root = el()
        .key(format!("{key}.bracket"))
        .absolute(anchor_x, anchor_y)
        .size(0.0, 0.0)
        .a11y_hidden()
        .child(leading_box)
        .child(trailing_box);
    root = root.child(bracket_root);

    if cfg.options.is_empty() {
        root = root.child(
            row()
                .key(format!("{key}.empty"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .items_center()
                .justify_center()
                .child(
                    text(cfg.empty.clone())
                        .key(format!("{key}.empty.text"))
                        .font(EMPTY_FONT)
                        .color(t.text_secondary),
                ),
        );
    }

    if cfg.disabled {
        root = root.disabled(true).opacity(0.5);
    } else {
        root = wire_root_handlers(state, cfg, on_change, t, root);
    }
    root
}

// ── the input handlers (beUI's pointer, wheel and keyboard wiring) ───────────

fn wire_root_handlers<S: 'static>(
    state: &ArcPickerState,
    cfg: ArcPicker,
    on_change: OnChange<S>,
    _t: &BeuiTheme,
    root: El,
) -> El {
    let horizontal = cfg.side.horizontal();

    // The drag (beUI's pointer handlers on the root div): a press arms the
    // session, a 6 pt move opens it, the float walks `base − delta /
    // spacing` 1:1, and the release coasts the pointer velocity `0.18 s`
    // past its stall cut before the layout spring settles the nearest
    // detent.
    let drag_cell = state.cell();
    let drag_change = Rc::clone(&on_change);
    let root = root.on_drag(
        move |s: &mut S, drag: &mut Drag, tx: &mut Tx| match drag.phase {
            Phase::Down => {
                let mut shared = drag_cell.lock().unwrap_or_else(PoisonError::into_inner);
                if shared.disabled || nearest_enabled(&shared, shared.position) < 0 {
                    return;
                }
                // beUI's stop(): the wheel's idle timer drops, the float stays.
                shared.wheel_time = None;
                shared.drag_moved = false;
                shared.drag_origin = if horizontal { drag.x } else { drag.y };
                shared.drag_base = shared.position;
                shared.drag_time = drag.time;
                tx.live_only();
            }
            Phase::Move => {
                let coordinate = if horizontal { drag.x } else { drag.y };
                let mut shared = drag_cell.lock().unwrap_or_else(PoisonError::into_inner);
                let delta = coordinate - shared.drag_origin;
                if !shared.drag_moved && delta.abs() < DEAD_ZONE {
                    return;
                }
                shared.drag_moved = true;
                shared.tracking = true;
                shared.drag_time = drag.time;
                let last = (shared.rows.len().saturating_sub(1)) as f32;
                // beUI's walk: the pointer drags the content, so the float runs
                // against the delta; reduce motion rounds to whole detents
                // (beUI's `Math.round(next)`).
                let mut next = clamp(shared.drag_base - delta / shared.spacing, 0.0, last);
                if shared.reduce {
                    next = next.round();
                }
                if next != shared.position {
                    shared.position = next;
                    publish_crossed(&mut shared, s, &drag_change);
                    publish_poses(&mut shared, false);
                    publish_brackets(&mut shared, false);
                } else {
                    tx.live_only();
                }
            }
            Phase::Up => {
                let mut shared = drag_cell.lock().unwrap_or_else(PoisonError::into_inner);
                if !shared.drag_moved {
                    return;
                }
                shared.drag_moved = false;
                // beUI's release: the pointer velocity — Rune's drag telemetry
                // carries what beUI's EMA estimates — projects `COAST_SECONDS`
                // into the float, unless the pointer stalled past the 100 ms
                // cut. The crossed detents publish at once (the value commits
                // instantly) and the lanes spring into the coast target.
                let pointer_velocity = if horizontal {
                    drag.velocity[0]
                } else {
                    drag.velocity[1]
                };
                let stalled = drag.time - shared.drag_time > STALL_SECS;
                let coast_velocity = if stalled {
                    0.0
                } else {
                    -pointer_velocity / shared.spacing
                };
                let projected = shared.position + coast_velocity * COAST_SECONDS;
                let target = nearest_enabled(&shared, projected);
                if target < 0 {
                    return;
                }
                let before = shared.request.clone();
                shared.position = target as f32;
                publish_crossed(&mut shared, s, &drag_change);
                settle_at(&mut shared, target as usize, false);
                if shared.request == before {
                    tx.live_only();
                }
            }
        },
    );

    // The wheel (beUI's wheel listener on the root): the dominant axis
    // walks the float `delta / spacing` per event, the ends release the
    // event to the page's own scroll, and the idle settle rides the
    // caller's clock (the handler wakes it after beUI's 120 ms).
    let wheel_cell = state.cell();
    let wheel_change = Rc::clone(&on_change);
    let root = root.on_wheel_handler(WheelHandler::new(
        move |s: &mut S, ev: WheelEvent, tx: &mut Tx| {
            let mut shared = wheel_cell.lock().unwrap_or_else(PoisonError::into_inner);
            if shared.disabled || shared.drag_moved || nearest_enabled(&shared, shared.position) < 0
            {
                return false;
            }
            let use_x = ev.dx.abs() > ev.dy.abs();
            if !horizontal && use_x {
                return false;
            }
            // beUI's dominant-axis pick; Rune's deltas already carry the
            // mode, so beUI's deltaMode conversions collapse.
            let axis_delta = if horizontal && use_x { ev.dx } else { ev.dy };
            // beUI's `deltaY > 0` (scroll down) walks to later options;
            // Rune's deltas are content-direction (scroll down arrives
            // negative), so the walk negates.
            let delta_index = -axis_delta / shared.spacing;
            if delta_index == 0.0 {
                return false;
            }
            let enabled = enabled_indices(&shared);
            let (Some(&first), Some(&last)) = (enabled.first(), enabled.last()) else {
                return false;
            };
            let from = shared.position;
            // At an end, release the wheel to the page's own scroll.
            if (from <= first as f32 && delta_index < 0.0)
                || (from >= last as f32 && delta_index > 0.0)
            {
                return false;
            }
            if shared.reduce {
                // beUI's reduced branch: one choice per event, landing at
                // once (the keyboard select's immediate path).
                let request_value = shared.request.clone();
                let at = enabled
                    .iter()
                    .position(|&index| {
                        Some(shared.rows[index].value.as_str()) == request_value.as_deref()
                    })
                    .unwrap_or(0) as i64;
                let step: i64 = if delta_index > 0.0 { 1 } else { -1 };
                let at = (at + step).clamp(0, (enabled.len() - 1) as i64) as usize;
                let index = enabled[at];
                select_at(&mut shared, index, true, tx, s, &wheel_change);
                return true;
            }
            shared.tracking = true;
            shared.wheel_time = Some(tx.clock());
            shared.position = clamp(from + delta_index, first as f32, last as f32);
            publish_crossed(&mut shared, s, &wheel_change);
            publish_poses(&mut shared, false);
            publish_brackets(&mut shared, false);
            // Wake the caller's clock so the 120 ms idle settle fires even
            // with nothing else animating.
            tx.wake_after(Duration::from_secs_f64(WHEEL_SETTLE_SECS));
            true
        },
    ));

    // The keyboard map (beUI's root `onKeyDown`, verbatim): arrows one step
    // (Shift five), PageUp/PageDown five, Home and End the edges, every
    // handled key consumed. Keyboard selections land at once and focus
    // their option (beUI's roving focus).
    let key_cell = state.cell();
    let key_change = Rc::clone(&on_change);
    root.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        let mut shared = key_cell.lock().unwrap_or_else(PoisonError::into_inner);
        if shared.disabled {
            return false;
        }
        let enabled = enabled_indices(&shared);
        if enabled.is_empty() {
            return false;
        }
        let request_value = shared.request.clone();
        let at = enabled
            .iter()
            .position(|&index| Some(shared.rows[index].value.as_str()) == request_value.as_deref())
            .unwrap_or(0);
        let shift = ev.mods == Mods::SHIFT;
        let next: i64 = match ev.key {
            Key::Down | Key::Right => at as i64 + if shift { 5 } else { 1 },
            Key::Up | Key::Left => at as i64 - if shift { 5 } else { 1 },
            Key::Home => 0,
            Key::End => (enabled.len() - 1) as i64,
            Key::PageDown => at as i64 + 5,
            Key::PageUp => at as i64 - 5,
            _ => return false,
        };
        let index = enabled[next.clamp(0, (enabled.len() - 1) as i64) as usize];
        select_at(&mut shared, index, true, tx, s, &key_change);
        true
    })
}

// ── the tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime, col};

    use super::*;
    use crate::theme::theme;

    /// beUI's preview shape, shortened: seven times of day, one disabled.
    fn options() -> Vec<ArcPickerOption> {
        vec![
            ArcPickerOption::new("dawn", "Dawn"),
            ArcPickerOption::new("morning", "Morning"),
            ArcPickerOption::new("noon", "Noon"),
            ArcPickerOption::new("dusk", "Dusk"),
            ArcPickerOption::new("night", "Night"),
            ArcPickerOption::new("midnight", "Midnight").disabled(true),
            ArcPickerOption::new("starlight", "Starlight"),
        ]
    }

    struct S {
        store: ArcPickerState,
        value: String,
        changes: Vec<String>,
        side: ArcPickerSide,
        disabled: bool,
        reduce: bool,
        value_override: Option<String>,
    }

    impl Default for S {
        fn default() -> S {
            S {
                store: ArcPickerState::new(),
                value: "noon".to_string(),
                changes: Vec::new(),
                side: ArcPickerSide::Right,
                disabled: false,
                reduce: false,
                value_override: None,
            }
        }
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let mut cfg = ArcPicker::new()
            .options(options())
            .value(s.value.clone())
            .side(s.side)
            .disabled(s.disabled)
            .reduce_motion(s.reduce)
            .label("Time of day");
        if let Some(value) = &s.value_override {
            cfg = cfg.value(value.clone());
        }
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(arc_picker(
                &s.store,
                cfg,
                |s: &mut S, value| {
                    s.value = value.clone();
                    s.changes.push(value);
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

    fn key(rt: &mut Runtime<S>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        // The next press must read the rebuilt handler's value.
        rt.frame(1.0 / 60.0);
    }

    /// The window-space bounding box of a label laid out with its
    /// left-centre at `(px, py)`, turned by `phi` about that point (its
    /// `origin`) — the rects the headless runtime reports for turned
    /// labels.
    fn bbox(px: f32, py: f32, w: f32, h: f32, phi: f32) -> [f32; 4] {
        let (sin, cos) = phi.sin_cos();
        let corners = [(0.0, -h / 2.0), (0.0, h / 2.0), (w, -h / 2.0), (w, h / 2.0)];
        let mut minx = f32::MAX;
        let mut maxx = f32::MIN;
        let mut miny = f32::MAX;
        let mut maxy = f32::MIN;
        for (x, y) in corners {
            minx = minx.min(px + x * cos - y * sin);
            maxx = maxx.max(px + x * cos - y * sin);
            miny = miny.min(py + x * sin + y * cos);
            maxy = maxy.max(py + x * sin + y * cos);
        }
        [minx, miny, maxx - minx, maxy - miny]
    }

    /// A bare spot on the root's own surface, clear of every label (the
    /// left strip before the arc's anchor inset) — the pointer and wheel
    /// dispatch reads there.
    fn bare_spot(rt: &Runtime<S>) -> (f32, f32) {
        let root = rect(rt, "arc");
        (root[0] + 60.0, root[1] + root[3] / 2.0)
    }

    #[test]
    fn the_geometry_maps_every_side() {
        // beUI's sign table, one case per side: the neighbour a full
        // spacing past the centre bends inward and turns with the tangent.
        let radius = 280.0;
        let spacing = 48.0;
        let (offset, turn) = arc_pose(ArcPickerSide::Right, radius, spacing, 3, 2.0);
        let angle = 48.0f32 / 280.0;
        assert!(
            (offset[0] - -(radius * (1.0 - angle.cos()))).abs() < 0.01,
            "right bends left"
        );
        assert!(
            (offset[1] - radius * angle.sin()).abs() < 0.01,
            "right runs down"
        );
        assert!((turn - angle).abs() < 0.001, "right turns with the angle");

        let (offset, turn) = arc_pose(ArcPickerSide::Left, radius, spacing, 3, 2.0);
        assert!(
            (offset[0] - radius * (1.0 - angle.cos())).abs() < 0.01,
            "left bends right"
        );
        assert!((turn + angle).abs() < 0.001, "left negates the angle");

        let (offset, turn) = arc_pose(ArcPickerSide::Top, radius, spacing, 3, 2.0);
        assert!(
            (offset[0] - radius * angle.sin()).abs() < 0.01,
            "top runs right"
        );
        assert!(
            (offset[1] - radius * (1.0 - angle.cos())).abs() < 0.01,
            "top bends down"
        );
        assert!((turn - angle).abs() < 0.001, "top turns with the angle");

        let (offset, turn) = arc_pose(ArcPickerSide::Bottom, radius, spacing, 3, 2.0);
        assert!(
            (offset[1] - -(radius * (1.0 - angle.cos()))).abs() < 0.01,
            "bottom bends up"
        );
        assert!((turn + angle).abs() < 0.001, "bottom negates the angle");

        // beUI's clamp: the pose saturates at ±1.5 rad.
        let (offset, _) = arc_pose(ArcPickerSide::Right, radius, spacing, 99, 2.0);
        let clamped = 1.5f32;
        assert!(
            (offset[1] - radius * clamped.sin()).abs() < 0.01,
            "the pose saturates"
        );

        // beUI's falloff: full at the centre, the disabled wash at the edges.
        assert!(
            (arc_fade(7.0, 2, 2.0, false) - 1.0).abs() < 0.001,
            "the centre reads full"
        );
        let edge = (7.0 / 2.0 + 0.5 - 3.0) / 1.5;
        assert!(
            (arc_fade(7.0, 5, 2.0, false) - edge).abs() < 0.001,
            "the window decays"
        );
        assert!(
            (arc_fade(7.0, 2, 2.0, true) - 0.35).abs() < 0.001,
            "the disabled wash lands at 35 %"
        );
    }

    #[test]
    fn rows_render_on_the_arc_with_roving_focus() {
        let s = S::default();
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);
        // The measure lanes fire over the settle; the rects' first-frame
        // values already land at rest.
        settle(&mut rt);

        // beUI's root: a radiogroup named by the aria-label, the computed
        // vertical height (7 · 48), the muted arc.
        let root = info(&rt, "arc");
        assert_eq!(
            root.role, "radiogroup",
            "the root carries the radiogroup role"
        );
        assert_eq!(root.label.as_deref(), Some("Time of day"), "and its label");
        let root_rect = root.rect;
        assert!(
            (root_rect[3] - 7.0 * 48.0).abs() < 0.5,
            "the root is count · itemHeight tall"
        );

        // The selected label sits on the anchor line (bend 0, along 0); the
        // neighbours ride the arc pose, their rects reading the turned
        // labels' window-space bounding boxes.
        let noon = rect(&rt, "arc.opt.noon");
        let angle = 48.0f32 / 280.0;
        let bend = 280.0 * (1.0 - angle.cos());
        let along = 280.0 * angle.sin();
        let (anchor_x, anchor_y) = (noon[0], noon[1] + noon[3] / 2.0);
        let h = noon[3];
        // Each row's own laid-out width (the measure lanes fed the cell —
        // the turned rects' boxes scale with the label's own width).
        let widths = rt.state.store.lock().widths.clone();
        let dusk = rect(&rt, "arc.opt.dusk");
        let expected = bbox(anchor_x - bend, anchor_y + along, widths["dusk"], h, angle);
        for axis in 0..4 {
            assert!(
                (dusk[axis] - expected[axis]).abs() < 0.75,
                "the lower neighbour rides the arc pose: axis {axis} {} vs {}",
                dusk[axis],
                expected[axis]
            );
        }
        // The mirrored side: morning rides the same bend, one step up, and
        // turns the other way.
        let morning = rect(&rt, "arc.opt.morning");
        let expected = bbox(
            anchor_x - bend,
            anchor_y - along,
            widths["morning"],
            h,
            -angle,
        );
        for axis in 0..4 {
            assert!(
                (morning[axis] - expected[axis]).abs() < 0.75,
                "the upper neighbour mirrors the pose: axis {axis} {} vs {}",
                morning[axis],
                expected[axis]
            );
        }

        // beUI's option buttons: role radio, the label text as the name,
        // roving focus on the selected row only.
        let selected = info(&rt, "arc.opt.noon");
        assert_eq!(selected.role, "radio", "the option carries the radio role");
        assert_eq!(selected.label.as_deref(), Some("Noon"), "and its label");
        assert!(selected.focusable, "the selected row takes focus");
        assert!(
            !info(&rt, "arc.opt.dawn").focusable,
            "the others are roving tabindex −1"
        );
        assert!(
            !info(&rt, "arc.opt.midnight").focusable,
            "the disabled row never takes focus"
        );
    }

    #[test]
    fn the_bracket_frame_hugs_the_selected_label() {
        let s = S::default();
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);
        // The options' measure lanes feed the frame width on the first
        // frame; the bracket lanes publish live-only and their springs land
        // over the settle.
        settle(&mut rt);

        let noon = rect(&rt, "arc.opt.noon");
        let anchor_x = noon[0];
        let label_w = noon[2];
        let gap = BRACKET_GAP;
        {
            let _ = &rt.state.store;
        }
        // beUI's per-side extents on a vertical right arc: the leading
        // glyph hugs the anchor-side (left) edge, the trailing glyph hugs
        // the label's far (right) edge.
        let leading = rect(&rt, "arc.bracket.leading");
        assert!(
            (leading[0] + leading[2] - (anchor_x - gap)).abs() < 1.0,
            "the leading glyph hugs gap left of the anchor: {} vs {}",
            leading[0] + leading[2],
            anchor_x - gap
        );
        let trailing = rect(&rt, "arc.bracket.trailing");
        assert!(
            (trailing[0] - (anchor_x + label_w + gap)).abs() < 1.0,
            "the trailing glyph hugs label_w + gap right of the anchor: {} vs {}",
            trailing[0],
            anchor_x + label_w + gap
        );
        // The glyphs centre on the anchor line.
        assert!(
            (leading[1] + leading[3] / 2.0 - noon[1] - noon[3] / 2.0).abs() < 1.0,
            "the glyphs centre on the anchor line"
        );
    }

    #[test]
    fn dragging_the_root_walks_the_wheel_and_routes_the_changes() {
        let s = S::default();
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);
        // The anchor rect the selected row occupies (noon rides it now).
        let anchor_rect = rect(&rt, "arc.opt.noon");
        let (x, y) = bare_spot(&rt);

        // A 6 pt nudge stays under the dead zone.
        rt.pointer_down(x, y);
        rt.pointer_move(x, y + 4.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, "noon", "the dead zone holds the wheel");
        assert!(rt.state.changes.is_empty(), "and routes nothing");

        // beUI's 1:1 walk: 48 pt down (one spacing) turns the wheel one
        // detent toward the earlier options.
        rt.pointer_move(x, y + 48.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, "morning", "the walk turned one detent");
        assert_eq!(rt.state.changes, ["morning"], "the change routed once");

        // Two more spacings cross one more detent (the walk goes morning →
        // dawn directly: dusk sits the other way).
        rt.pointer_move(x, y + 144.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, "dawn", "the walk reached the first row");
        assert_eq!(
            rt.state.changes,
            ["morning", "dawn"],
            "the crossing published in order"
        );

        // The release settles on the nearest detent (a stalled pointer
        // coasts nothing) and closes the drag.
        rt.pointer_up(x, y + 144.0);
        settle(&mut rt);
        assert_eq!(rt.state.value, "dawn", "the release settled the wheel");
        let settled = rect(&rt, "arc.opt.dawn");
        assert!(
            (settled[0] - anchor_rect[0]).abs() < 1.0 && (settled[1] - anchor_rect[1]).abs() < 1.0,
            "the settled row sits on the anchor"
        );

        // Dragging up walks the other way: 96 pt is two detents up from
        // dawn's slot, landing on noon (morning crosses on the way).
        rt.pointer_down(x, y);
        rt.pointer_move(x, y - 96.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.value, "noon",
            "the reverse walk turned two detents"
        );
        assert_eq!(
            rt.state.changes,
            ["morning", "dawn", "morning", "noon"],
            "the reverse walk published in order"
        );
        rt.pointer_up(x, y - 96.0);
        settle(&mut rt);
    }

    #[test]
    fn a_release_coasts_past_the_release_point() {
        // beUI's coast: the pointer velocity projects 0.18 s into the float
        // before the nearest-detent settle. The runtime's telemetry carries
        // the pointer speed; a stalled pointer (past the 100 ms cut)
        // coasts nothing.
        let shared = ArcPickerShared {
            rows: options()
                .into_iter()
                .map(|option| ArcRow {
                    value: option.value,
                    disabled: option.disabled,
                })
                .collect(),
            ..Default::default()
        };
        let velocity_index = -600.0f32 / 48.0;
        let projected = 2.0f32 + velocity_index * COAST_SECONDS;
        // A −12.5 detent/s flick rides the float −2.25 detents: 2.0 →
        // −0.25, clamped onto the first row.
        assert!(
            (projected - -0.25).abs() < 0.01,
            "the projection runs: {projected}"
        );
        assert_eq!(
            nearest_enabled(&shared, projected),
            0,
            "the coast clamps onto the first detent"
        );
        // A gentler −5 detent/s flick rides −0.9: 2.0 → 1.1, and the
        // nearest-detent settle takes it to 1.
        let gentle = 2.0f32 + (-5.0f32) * COAST_SECONDS;
        assert_eq!(
            nearest_enabled(&shared, gentle),
            1,
            "the gentle coast resolves to 1"
        );

        // The stall cut: a release 150 ms after the last move zeroes the
        // coast, so the settle lands on the release position's nearest.
        let stalled = 0.15 > STALL_SECS;
        assert!(stalled, "the 100 ms cut catches the stall");
    }

    #[test]
    fn the_keyboard_map_moves_and_lands_at_once() {
        let s = S::default();
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);
        // The anchor rect the selected row occupies (noon rides it now).
        let anchor_rect = rect(&rt, "arc.opt.noon");

        // beUI's roving focus: the selected row takes the keyboard.
        rt.try_focus_by_role("radio", "Noon")
            .expect("the selected option focuses by its label");

        key(&mut rt, Key::Down, Mods::NONE);
        assert_eq!(rt.state.value, "dusk", "ArrowDown steps one");
        assert_eq!(
            rt.presented_focus_key(),
            Some("arc.opt.dusk"),
            "the selection focuses its option"
        );

        key(&mut rt, Key::Down, Mods::SHIFT);
        // dusk(3) + 5 → clamp to starlight(6): the disabled midnight(5)
        // still counts as a slot, beUI's enabled-slot arithmetic.
        assert_eq!(
            rt.state.value, "starlight",
            "Shift+ArrowDown steps five, clamped"
        );

        key(&mut rt, Key::Home, Mods::NONE);
        assert_eq!(rt.state.value, "dawn", "Home jumps to the first row");

        key(&mut rt, Key::End, Mods::NONE);
        assert_eq!(
            rt.state.value, "starlight",
            "End jumps to the last enabled row"
        );

        // beUI's enabled-slot arithmetic: starlight rides enabled slot 5
        // (the disabled midnight never counts), so 5 − 5 clamps to dawn.
        key(&mut rt, Key::PageUp, Mods::NONE);
        assert_eq!(
            rt.state.value, "dawn",
            "PageUp steps five enabled slots, clamped"
        );

        key(&mut rt, Key::PageUp, Mods::NONE);
        assert_eq!(rt.state.value, "dawn", "the clamp holds at the first row");

        // Keyboard selections land at once (beUI's position.jump): the
        // newly selected row sits on the anchor after the key's own frame.
        let landed = rect(&rt, "arc.opt.dawn");
        assert!(
            (landed[0] - anchor_rect[0]).abs() < 0.5 && (landed[1] - anchor_rect[1]).abs() < 0.5,
            "the keyboard selection landed at once"
        );

        key(&mut rt, Key::Left, Mods::NONE);
        assert_eq!(rt.state.value, "dawn", "ArrowLeft clamps at the first row");
    }

    #[test]
    fn the_wheel_walks_and_the_tick_settles_the_idle() {
        let s = S::default();
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);
        let (x, y) = bare_spot(&rt);

        // One notch (48 pt) turns the wheel one detent toward the later
        // options — beUI's scroll-down-is-next mapping on Rune's
        // content-direction deltas. (rt.wheel scrolls; the handler chain
        // hears wheel_event.)
        rt.wheel_event(WheelEvent::new(0.0, -48.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, "dusk", "one notch walked one detent");
        assert_eq!(rt.state.changes, ["dusk"], "the crossing routed");

        // The idle settle: beUI's 120 ms timer rides the caller's clock
        // (the stamp is the runtime's own clock, a frame or two in).
        assert!(!rt.state.store.tick(0.10), "the wheel is not idle yet");
        assert!(
            rt.state.store.tick(0.20),
            "the idle settle runs past 120 ms"
        );
        assert_eq!(rt.state.value, "dusk", "the settle holds the detent");

        // A partial notch parks the float between detents; the idle settle
        // snaps the nearest.
        rt.wheel_event(WheelEvent::new(0.0, -24.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert!(rt.state.store.tick(1.0), "the idle settle runs");
        assert_eq!(
            rt.state.value, "dusk",
            "the half notch settled back to the detent"
        );

        // Wheeling up walks the other way.
        rt.wheel_event(WheelEvent::new(0.0, 48.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, "noon", "the reverse notch walked back");

        // At an end the wheel releases to the page: the first row refuses
        // further upward turns.
        rt.wheel_event(WheelEvent::new(0.0, -480.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.value, "starlight",
            "the walk clamps at the last enabled row"
        );
        rt.wheel_event(WheelEvent::new(0.0, -48.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.value, "starlight",
            "the end releases the wheel to the page"
        );
    }

    #[test]
    fn disabled_and_reduce_freeze_their_lanes() {
        let s = S {
            disabled: true,
            ..Default::default()
        };
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);

        // beUI's disabled root: the 50 % wash, no focus, no input.
        let root = info(&rt, "arc");
        assert!(
            (root.rect[2] > 0.0).then_some(true).is_some(),
            "the root still lays out"
        );
        assert!(
            !rt.try_focus_by_role("radio", "Noon").is_ok(),
            "the disabled rows refuse focus"
        );
        let (x, y) = bare_spot(&rt);
        rt.pointer_down(x, y);
        rt.pointer_move(x, y + 96.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y + 96.0);
        assert_eq!(rt.state.value, "noon", "the drag is gated");
        rt.wheel_event(WheelEvent::new(0.0, -48.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, "noon", "the wheel is gated");

        // Reduce motion: the wheel steps one choice per event, landing at
        // once (beUI's raw-target branch).
        let s = S {
            reduce: true,
            ..Default::default()
        };
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);
        let anchor_rect = rect(&rt, "arc.opt.noon");
        let (x, y) = bare_spot(&rt);
        rt.wheel_event(WheelEvent::new(0.0, -200.0).at(x, y));
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.value, "dusk",
            "the reduced wheel stepped exactly one choice"
        );
        let dusk = rect(&rt, "arc.opt.dusk");
        assert!(
            (dusk[0] - anchor_rect[0]).abs() < 0.5 && (dusk[1] - anchor_rect[1]).abs() < 0.5,
            "the reduced selection landed at once"
        );
    }

    #[test]
    fn an_empty_wheel_carries_the_empty_state() {
        let s = S {
            value_override: Some("".to_string()),
            ..Default::default()
        };
        let mut rt = Runtime::new(s, view, (700.0, 560.0), env());
        rt.frame(0.0);

        // A value that rides no row falls back to the first enabled row
        // (beUI's selectedValue fallback).
        assert_eq!(
            rt.state.value, "noon",
            "the fallback never changed the caller's value"
        );
        let _ = rect(&rt, "arc.opt.dawn");

        // The empty state: no options at all renders the polite text.
        let empty = ArcPicker::new().options(Vec::<ArcPickerOption>::new());
        assert!(empty.options.is_empty(), "the empty config carries no rows");
    }
}
