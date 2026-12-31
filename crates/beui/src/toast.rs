//! The beUI `Animated Toast Stack` (beui.dev's motion/animated-toast-stack),
//! ported from React + Motion to Rune element builders.
//!
//! beUI ships a Sonner-style pair: a `toast()` store (`toast.success()`,
//! `toast.loading()`, updates by id, `dismiss()`) and one `<Toaster />` that
//! renders the stack — pill toasts that tuck behind the newest (each layer
//! 6 pt further back and 5 % smaller), fan out into a list while someone
//! reads them (hover, focus, or a touch tap), swipe away past a distance or
//! a velocity threshold, and hold a status icon that crossfades when a
//! loading toast settles into success or error. Countdowns run per toast
//! (`useToastTimers`), pause while the stack is read, and a pointer leave
//! waits 120 ms before folding the list, so crossing the gap between two
//! toasts never closes it.
//!
//! The structural change the two runtimes force is the store itself: beUI's
//! stack renders through hooks over an external store
//! (`useSyncExternalStore`) with per-toast `setTimeout` countdowns, while
//! Rune's builders are pure functions of caller state. So the store and the
//! timers live in a caller-owned [`ToastState`] — the split-flap board's
//! caller-clock pattern. The `toast()` API becomes its methods
//! ([`ToastState::push`], [`ToastState::success`], [`ToastState::loading`],
//! [`ToastState::dismiss`], [`ToastState::clear`]); [`ToastState::tick`]
//! runs the countdowns from the poll every frame, holding them while the
//! stack is read (the hover flag arrives through the marquee's
//! [`El::on_hover_change_any`] shared cell — beUI's `reading` — with beUI's
//! 120 ms collapse grace, so crossing the gap never folds the list), and
//! [`ToastState::take_expired`] is beUI's `onAutoClose` edge. Presence rides
//! the runtime — arriving and leaving toasts play their transitions the way
//! the alert port does, and Rune's pop-layout removal matches beUI's
//! `AnimatePresence mode="popLayout"`.
//!
//! The stack's two reads carry verbatim. Closed, it shows only the newest
//! toast plus up to two ghost layers behind it — absolute inset pills on the
//! front row's own surface and shape, lifted `TUCK` pt and shrunk `SHRINK`
//! per level about the peeking edge (beUI's `transformOrigin: top center`),
//! each layer showing exactly TUCK pt. Read, it fans out: every visible
//! toast becomes a row, each one mounting from behind the front (`RISE ×
//! 1.5` with the shrink) and folding back there when the stack closes, while
//! a newer arrival folds the previous front toast back *tucked* behind
//! itself. A dismissal drops the toast back the way it came in (`RISE`),
//! and a swipe that passes beUI's release test (48 pt or 500 pt/s in an
//! allowed direction) arms the flung exit — beUI's `setFlung` — so the
//! removal carries the pill out sideways (±120 pt) or down its edge (±48
//! pt). The dismissal is the state's two-step: the drag handler records the
//! fling through the shared cell, the caller's dismiss marks the toast
//! `leaving` with that exit pose, and the next tick drops it from the list,
//! so the runtime plays the armed removal.
//!
//! The swipe itself rides [`El::on_drag`]: the pill follows the pointer at
//! beUI's dragElastic fractions (40 % toward an edge that dismisses, 4 %
//! against) through a smoothed [`Live`] offset — smoothed so a release that
//! stays under the thresholds glides back to rest the way beUI's
//! `dragConstraints { 0, 0 }` springs home — and the release test runs in
//! the handler on beUI's own math (`offset`, `velocity`, the dominant axis
//! `dragDirectionLock` picks). A status change swaps the icon and title in
//! place on beUI's SWAP tween (0.2 s, ±4 pt, a 2 px blur) through the
//! alert's keyed `child_exit` crossfade, and the loading icon is the
//! loader's quarter-arc two-ring spinner (beUI's faint 15 % track under an
//! `animate-spin` arc).
//!
//! Deferred from beUI's API with a note: the six screen anchors and the
//! `offset` / `mobileOffset` / `placement` / `portal` props are web layout —
//! the caller pins the returned layer (the position knob only steers the
//! rise direction, the cross-axis alignment and the allowed swipe edges);
//! the hotkey (Alt+T) and Escape handling are keymap wiring the caller owns
//! ([`ToastState::set_opened`] covers beUI's focus and touch-tap paths);
//! `toast.promise` composes from `loading` + `set_status` at the caller's
//! own settle (the async runtime owns the promise, and beUI's `Response.ok`
//! and `Error` checks are caller code); the sounds (rising mallet notes,
//! falling wooden knocks, the loading pop — one per update, error first) are
//! an audio lane the headless port does not exercise, as the CTA buttons
//! noted; `className` / `classNames` become the caller's own builder
//! chaining; the `icons` / `renderToast` slots compose at the call site from
//! the caller's own elements; and beUI's tab-hidden pause rides the
//! runtime's own idle handling.

use std::collections::HashMap;
use std::rc::Rc;

use std::sync::{Arc, Mutex, PoisonError};

type OnDismiss<S> = Rc<dyn Fn(&mut S, &str) + 'static>;
type OnAction<S> = Rc<dyn Fn(&mut S, ToastPress) + 'static>;

use rune::tok::type_;
use rune::{
    Color, Curve, Drag, Easing, Effect, El, Live, LiveRegion, Phase, Spring, TextStyle, Transition,
    Tx, Vec2, col, el, row, text,
};

use crate::theme::BeuiTheme;

// ── beUI's stack constants, verbatim ────────────────────────────────────────

/// Older toasts tuck behind the newest: each layer 6 pt further back
/// (beUI's `TUCK`).
const TUCK: f32 = 6.0;
/// …and 5 % smaller per layer (beUI's `SHRINK`).
const SHRINK: f32 = 0.05;
/// Back layers drawn behind the newest toast while the stack is closed
/// (beUI's `BACK_LAYERS`).
const BACK_LAYERS: usize = 2;
/// Toasts rise this far as they arrive and drop it again as they leave
/// (beUI's `RISE`).
const RISE: f32 = 8.0;
/// Closing waits this long after the pointer leaves, so moving the pointer
/// across the gap between two toasts never folds the list (beUI's
/// `COLLAPSE_DELAY`, 120 ms).
const COLLAPSE_DELAY: f64 = 0.12;
/// A swipe this far (pt) dismisses (beUI's `SWIPE_DISTANCE`).
const SWIPE_DISTANCE: f32 = 48.0;
/// A swipe this fast (pt/s) dismisses (beUI's `SWIPE_SPEED`).
const SWIPE_SPEED: f32 = 500.0;
/// A fling carries the pill out ±120 pt along the drag (beUI's
/// `x: sign * 120`).
const FLING_X: f32 = 120.0;
/// …or ±48 pt down a vertical edge (beUI's `y: sign * 48`).
const FLING_Y: f32 = 48.0;
/// The pill follows the pointer at this fraction toward an edge that
/// dismisses (beUI's `dragElastic` 0.4).
const ELASTIC_FREE: f32 = 0.4;
/// …and barely at all against one that doesn't (beUI's 0.04).
const ELASTIC_HELD: f32 = 0.04;

/// beUI's `EASE_OUT` — `cubic-bezier(0.16, 1, 0.3, 1)` (lib/ease.ts).
const EASE_OUT: Easing = Easing::cubic(0.16, 1.0, 0.3, 1.0);
/// beUI's enter tween (`ENTER { duration: 0.22, ease: EASE_OUT }`).
const ENTER: Curve = Curve::Tween {
    duration: 0.22,
    easing: EASE_OUT,
};
/// beUI's exit tween (`EXIT { duration: 0.16, ease: EASE_OUT }`).
const EXIT: Curve = Curve::Tween {
    duration: 0.16,
    easing: EASE_OUT,
};
/// beUI's reduced-motion fade (`FADE { duration: 0.12, ease: EASE_OUT }`).
const FADE: Curve = Curve::Tween {
    duration: 0.12,
    easing: EASE_OUT,
};
/// beUI's status swap (`SWAP { duration: 0.2, ease: EASE_OUT }` in
/// toast-body.tsx — the icon and title crossfade on a status change).
const SWAP: Curve = Curve::Tween {
    duration: 0.2,
    easing: EASE_OUT,
};
/// How far the swap travels (beUI's `y: ±4`).
const SWAP_TRAVEL: f32 = 4.0;
/// How much the swap blurs (beUI's `filter: blur(2px)`).
const SWAP_BLUR: f32 = 2.0;
/// The swipe follow's spring: fast enough that the pill tracks the pointer
/// within a frame or two, springy enough that a release under the
/// thresholds glides back to rest (beUI's `dragConstraints { 0, 0 }`
/// spring-back).
const FOLLOW: Spring = Spring::smooth(0.08, 0.0);

/// Pill height (`h-9`).
const PILL_H: f32 = 36.0;
/// Card corner radius (`rounded-2xl`); a plain pill is a full circle.
const CARD_RADIUS: f32 = 16.0;
/// The stack section's radius (`rounded-[22px]` — the focus-ring host).
const STACK_RADIUS: f32 = 22.0;
/// The anchored layer's width (`w-in(22.5rem, …)` = 360 pt — the widest a
/// toast gets, so the stack never resizes or re-centres under a leaving
/// toast).
const STACK_W: f32 = 360.0;
/// Default countdown (beUI's `duration: 4000`).
const DEFAULT_DURATION: f64 = 4.0;
/// Gap between toasts in the open list (beUI's `gap`).
const DEFAULT_GAP: f32 = 8.0;
/// Status icon slot (`size-4`) and its stroke weight (beUI's
/// `strokeWidth 1.6`).
const ICON: f32 = 16.0;
const STROKE: f32 = 1.6;
/// Title and body copy (`text-[13px] leading-[18px]`; the title is medium).
const TITLE: TextStyle = TextStyle {
    size: 13.0,
    weight: 500.0,
    line_height: 18.0,
    tracking: 0.0,
    ..type_::BODY
};
const BODY: TextStyle = TextStyle {
    size: 13.0,
    weight: 400.0,
    line_height: 18.0,
    tracking: 0.0,
    ..type_::BODY
};
/// Action and cancel labels (`text-[13px] font-medium`).
const BUTTON_FONT: TextStyle = TextStyle {
    size: 13.0,
    weight: 500.0,
    line_height: 18.0,
    tracking: 0.0,
    ..type_::BODY
};
/// Action, cancel and close control (`h-7` / `size-7`), `px-3` labels.
const ACTION_H: f32 = 28.0;
const ACTION_PX: f32 = 12.0;
/// The close glyph (`size-3.5`), rebuilt from two crossed bars.
const CLOSE_X: f32 = 14.0;
/// Gaps beUI's Tailwind classes name: `gap-2` between icon, content and
/// actions, `gap-0.5` inside the actions row and the card's content column.
const ROW_GAP: f32 = 8.0;
const ACTION_GAP: f32 = 2.0;
/// Padding beUI's classes name, per shape: the pill is `pl-2.5` with an icon
/// and `pl-3.5` without, `pr-1` with a trailing control and `pr-3.5`
/// without; the card is `py-2.5`, `pl-3` / `pl-3.5` and `pr-2` / `pr-3.5`.
const PILL_PL_ICON: f32 = 10.0;
const PILL_PL: f32 = 14.0;
const PILL_PR_TRAILING: f32 = 4.0;
const PILL_PR: f32 = 14.0;
const CARD_PY: f32 = 10.0;
const CARD_PL_ICON: f32 = 12.0;
const CARD_PL: f32 = 14.0;
const CARD_PR_TRAILING: f32 = 8.0;
const CARD_PR: f32 = 14.0;

// ── the toast record ────────────────────────────────────────────────────────

/// Status of a toast — its icon, its rich-color tint, and whether it ever
/// times out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastStatus {
    /// No icon, the plain surface (beUI's `neutral`).
    #[default]
    Neutral,
    /// Accent dot-and-stem glyph.
    Info,
    /// Two-ring spinner; never times out until it settles.
    Loading,
    /// Emerald ring-and-check glyph.
    Success,
    /// Amber triangle glyph.
    Warning,
    /// Red ring glyph.
    Error,
}

/// A pill button at the end of a toast — beUI's `AnimatedToastAction`.
/// Press it and the toast closes unless [`ToastAction::keeps_open`] is set
/// (beUI's `event.preventDefault()`); the cancel button always closes.
#[derive(Clone, Debug)]
pub struct ToastAction {
    /// Text of the button.
    pub label: String,
    /// Keep the toast open after the press (beUI's `preventDefault`).
    pub keeps_open: bool,
}

impl ToastAction {
    /// An action that closes the toast when pressed.
    pub fn new(label: impl Into<String>) -> ToastAction {
        ToastAction {
            label: label.into(),
            keeps_open: false,
        }
    }

    /// Keep the toast open after the press.
    pub fn keeps_open(mut self, yes: bool) -> ToastAction {
        self.keeps_open = yes;
        self
    }
}

/// One toast. Built with [`Toast::new`] and its builders, handed to
/// [`ToastState::push`]; pushing the same `id` again updates that toast in
/// place.
#[derive(Clone)]
pub struct Toast {
    /// Unique key; pushing the same id updates that toast in place.
    pub id: String,
    /// Main line, one line that truncates.
    pub title: String,
    /// Muted second line, up to two lines — a description turns the pill
    /// into a small card (beUI's `toastShape`).
    pub description: Option<String>,
    /// Icon and rich-color tint; `Neutral` shows no icon.
    pub status: ToastStatus,
    /// Seconds before the toast closes on its own; `None` rides the stack's
    /// default, `Some(0.0)` or infinite keeps it open (beUI's `duration`).
    pub duration: Option<f64>,
    /// Swiping and closing work only when this is on (beUI's `dismissible`).
    pub dismissible: bool,
    /// Close button on for this toast; `None` rides the stack's.
    pub close_button: Option<bool>,
    /// Tint the pill in the status color; `None` rides the stack's.
    pub rich_colors: Option<bool>,
    /// Pill button at the end, such as Undo.
    pub action: Option<ToastAction>,
    /// Quiet button before the action, such as Cancel; always closes.
    pub cancel: Option<ToastAction>,
    /// The caller's own element in place of the built-in pill (beUI's `jsx`
    /// / `toast.custom`). The stack shows it alone, without back layers.
    pub custom: Option<El>,
    // ── port internals (beUI's timer entries, known-set and `flung`) ──
    pub(crate) remaining: Option<f64>,
    pub(crate) last_time: Option<f64>,
    /// Ticks left where a fresh arrival mounts from the rise-in pose
    /// (beUI's `fresh` — the known-set check).
    pub(crate) fresh: u8,
    /// Exit pose armed by a swipe past the thresholds (beUI's `flung`).
    pub(crate) flung: Option<[f32; 2]>,
    /// Marked by a dismissal; the stack builds it one more frame so the
    /// armed exit pose is the last built one, then the tick drops it and the
    /// removal plays.
    pub(crate) leaving: bool,
    pub(crate) leaving_since: Option<f64>,
}

impl Toast {
    /// A plain, dismissible toast with the given title.
    pub fn new(title: impl Into<String>) -> Toast {
        Toast {
            id: String::new(),
            title: title.into(),
            description: None,
            status: ToastStatus::Neutral,
            duration: None,
            dismissible: true,
            close_button: None,
            rich_colors: None,
            action: None,
            cancel: None,
            custom: None,
            remaining: None,
            last_time: None,
            fresh: 0,
            flung: None,
            leaving: false,
            leaving_since: None,
        }
    }

    /// Sets the id (pushing the same id again updates that toast in place).
    pub fn id(mut self, id: impl Into<String>) -> Toast {
        self.id = id.into();
        self
    }

    /// Adds the muted second line — the pill becomes a small card.
    pub fn description(mut self, description: impl Into<String>) -> Toast {
        self.description = Some(description.into());
        self
    }

    /// Sets the status (icon, tint, timeout behavior).
    pub fn status(mut self, status: ToastStatus) -> Toast {
        self.status = status;
        self
    }

    /// Seconds before the toast closes on its own (overrides the stack's).
    pub fn duration(mut self, secs: f64) -> Toast {
        self.duration = Some(secs);
        self
    }

    /// Blocks swiping and closing by hand.
    pub fn dismissible(mut self, yes: bool) -> Toast {
        self.dismissible = yes;
        self
    }

    /// Shows the close button on this toast (overrides the stack's).
    pub fn close_button(mut self, yes: bool) -> Toast {
        self.close_button = Some(yes);
        self
    }

    /// Tints the pill in the status color (overrides the stack's).
    pub fn rich_colors(mut self, yes: bool) -> Toast {
        self.rich_colors = Some(yes);
        self
    }

    /// Adds the action pill at the end (such as Undo).
    pub fn action(mut self, action: ToastAction) -> Toast {
        self.action = Some(action);
        self
    }

    /// Adds the quiet cancel pill before the action; it always closes.
    pub fn cancel(mut self, cancel: ToastAction) -> Toast {
        self.cancel = Some(cancel);
        self
    }

    /// Mounts the caller's own element in place of the built-in pill.
    pub fn custom(mut self, custom: El) -> Toast {
        self.custom = Some(custom);
        self
    }

    /// The effective countdown in seconds: the toast's own, or the stack's
    /// default; `None` when this toast never times out.
    fn effective_duration(&self, default: f64) -> Option<f64> {
        let time = self.duration.unwrap_or(default);
        if self.status == ToastStatus::Loading || !(time.is_finite() && time > 0.0) {
            None
        } else {
            Some(time)
        }
    }
}

// ── the store ───────────────────────────────────────────────────────────────

#[derive(Default)]
struct ToastShared {
    /// The pointer sits over the stack (beUI's `hovered`).
    pointer_over: bool,
    /// The caller opened the stack by hand (beUI's focus / touch-tap paths).
    opened: bool,
    /// The opened flag changed since the last tick.
    dirty: bool,
    /// Flings the drag handlers armed, waiting for the caller's dismiss.
    flings: Vec<(String, [f32; 2])>,
    /// One follow offset per toast id, bound as the pill's drag offset.
    drag_lives: HashMap<String, Live<[f32; 2]>>,
}

/// The beUI `toast()` store and `useToastTimers`, merged into one
/// caller-owned state — the split-flap board's caller-clock pattern. Own
/// the list, drive [`ToastState::tick`] from the poll every frame, and
/// build the stack with [`toast_stack`]:
///
/// ```rust,ignore
/// struct App { toasts: ToastState }
///
/// fn poll(s: &mut App, now: f64, _tx: &mut Tx) -> bool {
///     s.toasts.tick(now) // countdowns, hover pause, fling windows
/// }
/// ```
pub struct ToastState {
    toasts: Vec<Toast>,
    /// Most toasts kept; older ones drop off when a new one arrives
    /// (beUI's `limit`).
    limit: Option<usize>,
    /// The stack's default countdown in seconds (beUI's `duration: 4000`).
    duration: f64,
    /// Whether the stack grows up from the bottom edge — it steers the rise
    /// and the default exit (beUI's `edge`).
    from_bottom: bool,
    /// The last [`ToastState::tick`] clock.
    now: Option<f64>,
    /// When the pointer last left, for the collapse grace.
    left_at: Option<f64>,
    /// Ids whose time ran out since the last [`ToastState::take_expired`]
    /// (beUI's `onAutoClose` edge).
    expired: Vec<String>,
    /// The store changed since the last tick (a push, a dismissal, an
    /// update), so the caller's poll asks for the rebuild.
    dirty: bool,
    /// Flags and flings shared with the element handlers the builder
    /// installs (they capture an [`Arc`] clone; the poll reads it).
    shared: Arc<Mutex<ToastShared>>,
    seed: usize,
}

impl Default for ToastState {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastState {
    /// An empty store: a 4 s default countdown, no limit, the stack at the
    /// bottom edge. Nothing runs until the first [`ToastState::tick`].
    pub fn new() -> ToastState {
        ToastState {
            toasts: Vec::new(),
            limit: None,
            duration: DEFAULT_DURATION,
            from_bottom: true,
            now: None,
            left_at: None,
            expired: Vec::new(),
            dirty: false,
            shared: Arc::new(Mutex::new(ToastShared::default())),
            seed: 0,
        }
    }

    /// Sets the stack's default countdown in seconds (beUI's `duration`).
    pub fn duration(mut self, secs: f64) -> ToastState {
        self.duration = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            DEFAULT_DURATION
        };
        self
    }

    /// Keeps at most `max` toasts; older ones drop off as new ones arrive
    /// (beUI's `useAnimatedToastStack` `limit`).
    pub fn limit(mut self, max: usize) -> ToastState {
        self.limit = Some(max.max(1));
        self
    }

    /// Says the stack hangs from the top edge instead of the bottom, so
    /// arrivals drop in and exits rise back up (beUI's `edge: -1`). Match
    /// the stack's position knob.
    pub fn from_top(mut self) -> ToastState {
        self.from_bottom = false;
        self
    }

    /// Opens or closes the stack by hand — beUI's focus and touch-tap paths
    /// (the hotkey wiring is the caller's).
    pub fn set_opened(&self, yes: bool) {
        let mut shared = self.lock();
        if shared.opened != yes {
            shared.opened = yes;
            shared.dirty = true;
        }
    }

    /// The toasts on screen now, oldest first (beUI's `toast.getToasts()`).
    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    /// The ids whose time ran out since the last take (beUI's
    /// `onAutoClose`).
    pub fn take_expired(&mut self) -> Vec<String> {
        std::mem::take(&mut self.expired)
    }

    /// Whether someone is reading the stack right now — the pointer is over
    /// it, the caller opened it, or the pointer left within the collapse
    /// grace (beUI's `reading`).
    pub fn is_reading(&self) -> bool {
        let shared = self.lock();
        (shared.pointer_over || shared.opened) && !self.toasts.is_empty()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ToastShared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next_id(&mut self) -> String {
        self.seed += 1;
        format!("toast-{}", self.seed)
    }

    /// The rise direction's sign: +1 up from the bottom edge, −1 down from
    /// the top (beUI's `edge`).
    fn edge(&self) -> f32 {
        if self.from_bottom { 1.0 } else { -1.0 }
    }

    /// Where a dismissal drops the toast back to: the way it came in
    /// (beUI's `exit` for ids no longer in the stack).
    fn exit_pose(&self) -> [f32; 2] {
        [0.0, RISE * self.edge()]
    }

    /// The follow offset a toast's pill binds while it is swiped (its
    /// [`El::live_offset`]); created on demand.
    fn drag_live(&self, id: &str) -> Live<[f32; 2]> {
        self.lock()
            .drag_lives
            .entry(id.to_string())
            .or_insert_with(|| Live::new([0.0, 0.0]))
            .clone()
    }

    /// Marks a toast retired: it stays in the list one more frame so the
    /// armed exit pose is the last built one, then the tick drops it and the
    /// removal plays (beUI's AnimatePresence window).
    fn retire(&mut self, id: &str, pose: [f32; 2]) {
        if let Some(toast) = self.toasts.iter_mut().find(|t| t.id == id) {
            if toast.leaving {
                return;
            }
            toast.flung = Some(pose);
            toast.leaving = true;
            toast.leaving_since = Some(self.now.unwrap_or(0.0));
        }
    }

    /// Adds a toast, or updates the one with the same id in place. An update
    /// keeps its countdown unless it sets a new `duration` (beUI's
    /// `createdAt` rule); a loading toast that settles starts a fresh one.
    /// Returns the id.
    pub fn push(&mut self, toast: Toast) -> String {
        // beUI's upsert: an update keeps its countdown unless it sets a new
        // duration, and an update is never a fresh arrival. A toast on its
        // way out is gone from beUI's store already, so an update to its id
        // arrives as a brand-new toast.
        let id = if toast.id.is_empty() {
            self.next_id()
        } else {
            toast.id.clone()
        };
        let existing = self.toasts.iter_mut().find(|t| t.id == id && !t.leaving);
        if let Some(existing) = existing {
            self.dirty = true;
            let resets = toast.duration.is_some();
            let (remaining, last_time, fresh) =
                (existing.remaining, existing.last_time, existing.fresh);
            let custom = toast.custom.clone();
            *existing = toast;
            existing.id = id.clone();
            if resets {
                existing.remaining = None;
                existing.last_time = None;
            } else {
                existing.remaining = remaining;
                existing.last_time = last_time;
            }
            existing.fresh = fresh;
            existing.custom = custom;
            return id;
        }

        let mut toast = toast;
        toast.id = id.clone();
        toast.fresh = 2;
        toast.remaining = None;
        toast.last_time = None;
        self.toasts.push(toast);
        self.dirty = true;
        self.lock()
            .drag_lives
            .entry(id.clone())
            .or_insert_with(|| Live::new([0.0, 0.0]));
        // beUI's limit: older toasts drop off when a new one arrives —
        // retired, not dropped, so their exit plays.
        if let Some(limit) = self.limit {
            let overflow = self
                .toasts
                .iter()
                .filter(|t| !t.leaving)
                .count()
                .saturating_sub(limit.max(1));
            if overflow > 0 {
                let exit = self.exit_pose();
                let drop: Vec<String> = self
                    .toasts
                    .iter()
                    .filter(|t| !t.leaving)
                    .take(overflow)
                    .map(|t| t.id.clone())
                    .collect();
                for id in &drop {
                    self.retire(id, exit);
                }
            }
        }
        id
    }

    /// beUI's `toast()` — a plain toast with no icon.
    pub fn message(&mut self, title: impl Into<String>) -> String {
        self.push(Toast::new(title))
    }

    /// beUI's `toast.success()`.
    pub fn success(&mut self, title: impl Into<String>) -> String {
        self.push(Toast::new(title).status(ToastStatus::Success))
    }

    /// beUI's `toast.info()`.
    pub fn info(&mut self, title: impl Into<String>) -> String {
        self.push(Toast::new(title).status(ToastStatus::Info))
    }

    /// beUI's `toast.warning()`.
    pub fn warning(&mut self, title: impl Into<String>) -> String {
        self.push(Toast::new(title).status(ToastStatus::Warning))
    }

    /// beUI's `toast.error()`.
    pub fn error(&mut self, title: impl Into<String>) -> String {
        self.push(Toast::new(title).status(ToastStatus::Error))
    }

    /// beUI's `toast.loading()` — spins and never times out; update it by
    /// id when the work is done.
    pub fn loading(&mut self, title: impl Into<String>) -> String {
        self.push(Toast::new(title).status(ToastStatus::Loading))
    }

    /// Sets a toast's status by id — a loading toast that settles starts a
    /// fresh full countdown (beUI's timer entry was deleted while it spun).
    pub fn set_status(&mut self, id: &str, status: ToastStatus) {
        if let Some(toast) = self.toasts.iter_mut().find(|t| t.id == id) {
            toast.status = status;
            if status == ToastStatus::Loading {
                toast.remaining = None;
                toast.last_time = None;
            }
            self.dirty = true;
        }
    }

    /// Sets a toast's title by id (the label crossfades in place).
    pub fn set_title(&mut self, id: &str, title: impl Into<String>) {
        if let Some(toast) = self.toasts.iter_mut().find(|t| t.id == id) {
            toast.title = title.into();
            self.dirty = true;
        }
    }

    /// Sets a toast's description by id.
    pub fn set_description(&mut self, id: &str, description: impl Into<String>) {
        if let Some(toast) = self.toasts.iter_mut().find(|t| t.id == id) {
            toast.description = Some(description.into());
            self.dirty = true;
        }
    }

    /// Removes one toast (beUI's `onDismiss`): a swipe's fling poses the
    /// exit, everything else drops back the way it came in.
    pub fn dismiss(&mut self, id: &str) {
        let pose = self
            .lock()
            .flings
            .iter()
            .find(|(pending, _)| pending == id)
            .map(|(_, pose)| *pose)
            .unwrap_or_else(|| self.exit_pose());
        self.lock().flings.retain(|(pending, _)| pending != id);
        if self.toasts.iter().any(|t| t.id == id) {
            self.retire(id, pose);
            self.dirty = true;
        }
    }

    /// Removes every toast (beUI's `toast.dismiss()` with no id) — each one
    /// drops back the way it came in.
    pub fn clear(&mut self) {
        let pose = self.exit_pose();
        let ids: Vec<String> = self
            .toasts
            .iter()
            .filter(|t| !t.leaving)
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.retire(&id, pose);
        }
        if !self.toasts.is_empty() {
            self.dirty = true;
        }
    }

    /// Runs the countdowns and the exit windows to the runtime clock. Call
    /// it from the poll every frame; the return says the list changed, so
    /// the caller's poll asks for the rebuild.
    pub fn tick(&mut self, now: f64) -> bool {
        let dt = self.now.map_or(0.0, |t| (now - t).max(0.0));
        self.now = Some(now);
        let mut dirty = std::mem::take(&mut self.dirty);
        {
            let mut shared = self.lock();
            dirty |= std::mem::take(&mut shared.dirty);
        }

        // beUI's `reading`: the pointer is over the stack, the caller opened
        // it, or the pointer left within the collapse grace. Countdowns hold
        // while someone reads, exactly like beUI's timers pause.
        let (pointer_over, opened) = {
            let shared = self.lock();
            (shared.pointer_over, shared.opened)
        };
        let grace = if pointer_over {
            self.left_at = None;
            true
        } else if let Some(left) = self.left_at {
            now - left < COLLAPSE_DELAY
        } else {
            self.left_at = Some(now);
            true
        };
        let reading = !self.toasts.is_empty() && (grace || opened);

        // Countdowns: loading never counts; a settle starts a fresh full
        // time; every other update keeps its remaining (beUI's
        // `createdAt:time` signature, keyed on the effective duration).
        let default = self.duration;
        let mut timed_out: Vec<String> = Vec::new();
        for toast in self.toasts.iter_mut() {
            if toast.leaving {
                continue;
            }
            let Some(time) = toast.effective_duration(default) else {
                toast.remaining = None;
                toast.last_time = None;
                continue;
            };
            if toast.last_time != Some(time) {
                toast.remaining = Some(time);
                toast.last_time = Some(time);
            } else if let Some(remaining) = toast.remaining.as_mut() {
                if !reading {
                    *remaining -= dt;
                }
                if *remaining <= 0.0 {
                    timed_out.push(toast.id.clone());
                }
            }
        }
        let mut changed = false;
        if !timed_out.is_empty() {
            let exit = self.exit_pose();
            for id in &timed_out {
                self.expired.push(id.clone());
                self.retire(id, exit);
            }
            changed = true;
        }

        // Retired toasts drop once a build has carried their armed exit
        // pose — the ones retired this very tick stay one more frame, the
        // ones retired before it drop now and the removal plays (beUI's
        // popLayout reflow under the exit).
        let before = self.toasts.len();
        self.toasts.retain(|toast| {
            !toast.leaving || toast.leaving_since.is_some_and(|since| since >= now)
        });
        if self.toasts.len() != before {
            changed = true;
        }
        let live: Vec<String> = self.toasts.iter().map(|t| t.id.clone()).collect();
        self.lock().drag_lives.retain(|id, _| live.contains(id));

        // The fresh window: a toast stops mounting from the rise-in pose
        // after its first frames on screen (beUI's known-set `fresh`).
        for toast in self.toasts.iter_mut() {
            if toast.fresh > 0 {
                toast.fresh -= 1;
            }
        }
        changed || dirty
    }
}

// ── the stack builder ───────────────────────────────────────────────────────

/// Screen edge the stack anchors to (beUI's `ToastPosition`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastPosition {
    /// Top-left corner.
    TopLeft,
    /// Top-centre edge.
    TopCenter,
    /// Top-right corner.
    TopRight,
    /// Bottom-left corner.
    BottomLeft,
    /// Bottom-centre edge (beUI's default).
    #[default]
    BottomCenter,
    /// Bottom-right corner.
    BottomRight,
}

impl ToastPosition {
    /// Whether the stack grows up from the bottom edge (beUI's `edge: +1`).
    pub fn from_bottom(self) -> bool {
        matches!(
            self,
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight
        )
    }
}

/// Directions a toast can be swiped away in (beUI's `swipeDirections`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwipeSet {
    /// Swipe left dismisses.
    pub left: bool,
    /// Swipe right dismisses.
    pub right: bool,
    /// Swipe up dismisses.
    pub top: bool,
    /// Swipe down dismisses.
    pub bottom: bool,
}

impl Default for SwipeSet {
    fn default() -> Self {
        SwipeSet {
            left: true,
            right: true,
            top: false,
            bottom: true,
        }
    }
}

impl SwipeSet {
    /// beUI's defaults: left, right, and toward the stack's edge.
    pub fn for_position(position: ToastPosition) -> SwipeSet {
        SwipeSet {
            bottom: position.from_bottom(),
            top: !position.from_bottom(),
            ..SwipeSet::default()
        }
    }

    /// Sets each direction (beUI's `swipeDirections` override).
    pub fn swiped(mut self, left: bool, right: bool, top: bool, bottom: bool) -> SwipeSet {
        self.left = left;
        self.right = right;
        self.top = top;
        self.bottom = bottom;
        self
    }

    fn allows(&self, direction: [f32; 2]) -> bool {
        if direction[0] < 0.0 {
            self.left
        } else if direction[0] > 0.0 {
            self.right
        } else if direction[1] < 0.0 {
            self.top
        } else {
            self.bottom
        }
    }

    /// The follow fractions per axis (beUI's per-direction `dragElastic`:
    /// it "pulls freely toward a direction that dismisses, barely against
    /// one that doesn't").
    fn elastic(&self) -> [f32; 2] {
        let horizontal = self.left || self.right;
        let vertical = self.top || self.bottom;
        [
            if horizontal {
                ELASTIC_FREE
            } else {
                ELASTIC_HELD
            },
            if vertical { ELASTIC_FREE } else { ELASTIC_HELD },
        ]
    }
}

/// Knobs for [`toast_stack`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct ToastStack {
    key: String,
    position: ToastPosition,
    /// How many toasts the stack holds on screen (beUI's `maxVisible`).
    max_visible: usize,
    /// Show the toasts as an open list all the time (beUI's `expand`).
    expand: bool,
    /// Space between toasts in the open list, in pt (beUI's `gap`).
    gap: f32,
    /// Close button on every toast (beUI's `closeButton`).
    close_button: bool,
    /// Tint each toast in its status color (beUI's `richColors`).
    rich_colors: bool,
    /// Directions a toast can be swiped away in.
    swipe: SwipeSet,
    /// beUI's reduced-motion branch: entrances and exits fade only.
    reduce_motion: bool,
}

impl Default for ToastStack {
    fn default() -> Self {
        let position = ToastPosition::BottomCenter;
        ToastStack {
            key: "toast".into(),
            position,
            max_visible: 3,
            expand: false,
            gap: DEFAULT_GAP,
            close_button: false,
            rich_colors: false,
            swipe: SwipeSet::for_position(position),
            reduce_motion: false,
        }
    }
}

impl ToastStack {
    /// beUI's defaults: bottom-centre, three visible, 8 pt gaps, no close
    /// button, plain colors, swipes left / right / toward the edge.
    pub fn new() -> ToastStack {
        ToastStack::default()
    }

    /// The stack's element key; rows key beneath it.
    pub fn key(mut self, key: impl Into<String>) -> ToastStack {
        self.key = key.into();
        self
    }

    /// Screen edge the stack aligns to; the swipe edges follow it (beUI's
    /// default directions) until [`ToastStack::swipe`] overrides them.
    pub fn position(mut self, position: ToastPosition) -> ToastStack {
        self.position = position;
        self.swipe = SwipeSet::for_position(position);
        self
    }

    /// Sets the swipe directions (beUI's `swipeDirections`).
    pub fn swipe(mut self, swipe: SwipeSet) -> ToastStack {
        self.swipe = swipe;
        self
    }

    /// How many toasts the stack holds on screen (beUI's `maxVisible`).
    pub fn max_visible(mut self, max: usize) -> ToastStack {
        self.max_visible = max.max(1);
        self
    }

    /// Shows the toasts as an open list all the time (beUI's `expand`).
    pub fn expand(mut self, yes: bool) -> ToastStack {
        self.expand = yes;
        self
    }

    /// Space between toasts in the open list, in pt (beUI's `gap`).
    pub fn gap(mut self, pts: f32) -> ToastStack {
        self.gap = if pts.is_finite() && pts >= 0.0 {
            pts
        } else {
            DEFAULT_GAP
        };
        self
    }

    /// Shows a close button on every toast; a toast's own `close_button`
    /// wins (beUI's `closeButton`).
    pub fn close_button(mut self, yes: bool) -> ToastStack {
        self.close_button = yes;
        self
    }

    /// Tints each toast in its status color; a toast's own `rich_colors`
    /// wins (beUI's `richColors`).
    pub fn rich_colors(mut self, yes: bool) -> ToastStack {
        self.rich_colors = yes;
        self
    }

    /// Turns swipe dismissal off (beUI's empty `swipeDirections`).
    pub fn no_swipe(mut self) -> ToastStack {
        self.swipe = SwipeSet {
            left: false,
            right: false,
            top: false,
            bottom: false,
        };
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> ToastStack {
        self.reduce_motion = yes;
        self
    }
}

/// A press on a toast's own buttons (beUI's `onClick(toast, event)`): the
/// action pill, or the cancel pill.
pub struct ToastPress {
    /// The pressed toast's id.
    pub id: String,
    /// True for the cancel pill, false for the action pill.
    pub cancel: bool,
}

/// Renders a beUI toast stack from the caller's [`ToastState`]. The caller
/// pins the returned layer (beUI's placement props are web layout) and
/// closes toasts through [`ToastState::dismiss`]; the callbacks report
/// dismissals (beUI's `onDismiss(id)`) and the actions' and cancel's
/// presses (beUI's `onClick(toast)`):
///
/// ```rust,ignore
/// toast_stack(
///     &s.toasts,
///     ToastStack::new(),
///     |s: &mut App, id| s.toasts.dismiss(id),
///     |s: &mut App, press: ToastPress| { /* Undo… */ },
///     &t,
/// )
/// ```
pub fn toast_stack<S: 'static>(
    state: &ToastState,
    cfg: ToastStack,
    on_dismiss: impl Fn(&mut S, &str) + 'static,
    on_action: impl Fn(&mut S, ToastPress) + 'static,
    t: &BeuiTheme,
) -> El {
    let on_dismiss: OnDismiss<S> = Rc::new(on_dismiss);
    let on_action: OnAction<S> = Rc::new(on_action);
    let edge: f32 = if cfg.position.from_bottom() {
        1.0
    } else {
        -1.0
    };
    let key = cfg.key.clone();

    // beUI's visible slice, newest last. Toasts on their way out still build
    // — their armed exit pose must be the last built one — so the shown rows
    // include them for their one-frame window, while the ghost count and the
    // open-list reads stay with the toasts that are staying.
    let alive: Vec<Toast> = state.toasts().to_vec();
    let open = (cfg.expand || state.is_reading()) && !alive.is_empty();
    let resting: Vec<Toast> = alive
        .iter()
        .filter(|toast| !toast.leaving)
        .cloned()
        .collect();
    let shown: Vec<Toast> = if open {
        alive.iter().rev().take(cfg.max_visible).cloned().collect()
    } else {
        alive.iter().rev().take(1).cloned().collect()
    };

    // beUI's back layers: ghost pills behind the newest while the stack is
    // closed — never under custom content, which stands alone.
    let custom = resting.last().is_some_and(|toast| toast.custom.is_some());
    let back_layers = if open || custom {
        0
    } else {
        resting.len().saturating_sub(1).min(BACK_LAYERS)
    };

    // The rows, newest first (beUI's DOM order; the cross-axis alignment
    // puts the front toast at the anchored edge).
    let mut stack = col()
        .key(format!("{key}.stack"))
        .radius(STACK_RADIUS)
        .gap(cfg.gap);
    stack = match cfg.position {
        ToastPosition::TopLeft | ToastPosition::BottomLeft => stack.items_start(),
        ToastPosition::TopRight | ToastPosition::BottomRight => stack.items_end(),
        _ => stack.items_center(),
    };
    // beUI's over/out on the section: the root is click-through, the rows
    // take the pointer, and hovering one opens the stack. The hover flag
    // rides the marquee's shared cell; the commit rebuilds, so the fan-out
    // happens on the over.
    let hover_cell = state.shared.clone();
    stack = stack.on_hover_change_any(move |hovered, _: &mut Tx| {
        hover_cell
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pointer_over = hovered;
    });

    for (depth, toast) in shown.iter().enumerate() {
        stack = stack.child(toast_row(
            state,
            cfg.clone(),
            toast.clone(),
            depth,
            edge,
            back_layers,
            &on_dismiss,
            &on_action,
            t,
        ));
    }

    // beUI's sr-only live region: every toast read politely, changes and
    // all. The timeline's sr-only idiom — pinned, zero-opacity, still in the
    // accessibility tree.
    let mut summary = String::new();
    for toast in state.toasts().iter().filter(|toast| !toast.leaving) {
        if !summary.is_empty() {
            summary.push('\n');
        }
        summary.push_str(&toast.title);
        if let Some(description) = &toast.description {
            summary.push_str(". ");
            summary.push_str(description);
        }
    }
    let live = el()
        .key(format!("{key}.live"))
        .size(0.0, 0.0)
        .opacity(0.0)
        .live_region(LiveRegion::Polite)
        .child(text(summary).key(format!("{key}.live.text")));

    // beUI's anchored layer: a constant width — the widest a toast gets.
    col()
        .key(key)
        .w(STACK_W)
        .items_center()
        .child(live)
        .child(stack)
}

/// One toast row: the enter/exit presence wrapper (beUI's `motion.li`), the
/// ghost back layers behind the front row, and the pill itself.
#[allow(clippy::too_many_arguments)]
fn toast_row<S: 'static>(
    state: &ToastState,
    cfg: ToastStack,
    toast: Toast,
    depth: usize,
    edge: f32,
    back_layers: usize,
    on_dismiss: &OnDismiss<S>,
    on_action: &OnAction<S>,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let id = toast.id.clone();
    let rich = toast.rich_colors.unwrap_or(cfg.rich_colors);
    let reduce = cfg.reduce_motion;

    // beUI's initial: a fresh front toast rises in from the edge, a toast
    // coming forward mounts tucked behind the front, and the open list's
    // older rows slide out from behind the front.
    let insertion = if reduce {
        Effect {
            opacity: 0.0,
            ..Effect::IDENTITY
        }
    } else if toast.fresh > 0 && depth == 0 {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, RISE * edge),
            ..Effect::IDENTITY
        }
    } else if depth == 0 {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, -TUCK * edge),
            scale: 1.0 - SHRINK,
            ..Effect::IDENTITY
        }
    } else {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, RISE * 1.5 * edge),
            scale: 1.0 - SHRINK,
            ..Effect::IDENTITY
        }
    };
    // beUI's exit variant: the fling a swipe armed, otherwise the drop back
    // the way it came in — unless the toast is still in the stack, in which
    // case it folds back tucked (the front stepping aside for a newer one)
    // or back behind the front (a row of the open list closing).
    let removal = if reduce {
        Effect {
            opacity: 0.0,
            ..Effect::IDENTITY
        }
    } else if let Some(flung) = toast.flung {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(flung[0], flung[1]),
            ..Effect::IDENTITY
        }
    } else if toast.leaving {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, RISE * edge),
            ..Effect::IDENTITY
        }
    } else if depth == 0 {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, -TUCK * edge),
            scale: 1.0 - SHRINK,
            ..Effect::IDENTITY
        }
    } else {
        Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, RISE * 1.5 * edge),
            scale: 1.0 - SHRINK,
            ..Effect::IDENTITY
        }
    };
    let enter_curve = if reduce { FADE } else { ENTER };
    let exit_curve = if reduce { FADE } else { EXIT };

    // The swipe follow: the pill's own Live offset, published by the drag
    // handler at beUI's elastic fractions, gliding home on a release that
    // stays under the thresholds.
    let drag_live = state.drag_live(&id);

    let mut wrapper = el()
        .key(format!("{key}.row.{id}"))
        .transition(Transition {
            insertion,
            removal,
            pop_layout: true,
            ..Transition::identity()
        })
        .transition_motion(enter_curve, exit_curve)
        .live_offset(drag_live.smooth(FOLLOW));

    // beUI's drag: `dragElastic` per direction, constraints { 0, 0 }, the
    // release test at 48 pt or 500 pt/s in an allowed direction. Only
    // dismissible toasts can swipe (beUI's `canSwipe`).
    if toast.dismissible {
        let swipe = cfg.swipe;
        let dismiss_cell = state.shared.clone();
        let fling_live = drag_live.clone();
        let id_move = id.clone();
        let id_up = id.clone();
        let on_dismiss = on_dismiss.clone();
        wrapper = wrapper.on_drag(move |s: &mut S, drag: &mut Drag, tx: &mut Tx| {
            let elastic = swipe.elastic();
            match drag.phase {
                Phase::Down => {
                    fling_live.set([0.0, 0.0]);
                    tx.live_only();
                }
                Phase::Move => {
                    fling_live.set([drag.dx * elastic[0], drag.dy * elastic[1]]);
                    tx.live_only();
                }
                Phase::Up => {
                    let [dx, dy] = [drag.dx, drag.dy];
                    let along = dx.abs() >= dy.abs();
                    let direction: [f32; 2] = if along {
                        [if dx < 0.0 { -1.0 } else { 1.0 }, 0.0]
                    } else {
                        [0.0, if dy < 0.0 { -1.0 } else { 1.0 }]
                    };
                    let distance = if along { dx.abs() } else { dy.abs() };
                    let speed = (if along {
                        drag.velocity[0]
                    } else {
                        drag.velocity[1]
                    })
                    .abs();
                    if swipe.allows(direction)
                        && (distance >= SWIPE_DISTANCE || speed >= SWIPE_SPEED)
                    {
                        let pose = if along {
                            [direction[0] * FLING_X, 0.0]
                        } else {
                            [0.0, direction[1] * FLING_Y]
                        };
                        dismiss_cell
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .flings
                            .push((id_move.clone(), pose));
                        // A drag release settles, which would complete the
                        // removal at once — the fling's exit is the point, so
                        // ask for the animated commit (beUI's AnimatePresence
                        // plays the flung exit regardless).
                        tx.animated();
                        on_dismiss(s, &id_up);
                    } else {
                        fling_live.set([0.0, 0.0]);
                        tx.live_only();
                    }
                }
            }
        });
    }

    // beUI's back layers, farthest first, inside the front row's box: the
    // row's own surface and shape, lifted TUCK per level about the peeking
    // edge and shrunk SHRINK per level — each layer shows exactly TUCK pt.
    for level in (1..=back_layers).rev() {
        let anchor_y = if edge > 0.0 { 0.0 } else { 1.0 };
        let ghost_pose = Effect {
            opacity: 0.0,
            offset: Vec2::new(0.0, TUCK * level as f32 * edge),
            scale: 1.0,
            anchor: Vec2::new(0.5, anchor_y),
            ..Effect::IDENTITY
        };
        let ghost = el()
            .key(format!("{key}.ghost.{id}.{level}"))
            .absolute(0.0, -TUCK * level as f32 * edge)
            .w_full()
            .h_full()
            .fill(surface_fill(&toast, rich, t))
            .border(1.0, surface_border(&toast, rich, t))
            .radius(shape_radius(&toast))
            .opacity(if level == 1 { 1.0 } else { 0.6 })
            .scale(1.0 - SHRINK * level as f32)
            .origin(0.5, anchor_y)
            .inert()
            .transition(Transition {
                insertion: ghost_pose,
                removal: ghost_pose,
                pop_layout: true,
                ..Transition::identity()
            })
            .transition_motion(ENTER, EXIT);
        wrapper = wrapper.child(ghost);
    }

    wrapper.child(pill(&key, &toast, rich, &cfg, on_dismiss, on_action, t))
}

/// One toast's pill (beUI's `ToastBody`): a 36 pt pill, or a small card when
/// it has a description; the status icon and the title crossfade on a
/// status or label change; actions, cancel and the close control trail.
fn pill<S: 'static>(
    key: &str,
    toast: &Toast,
    rich: bool,
    cfg: &ToastStack,
    on_dismiss: &OnDismiss<S>,
    on_action: &OnAction<S>,
    t: &BeuiTheme,
) -> El {
    if let Some(custom) = &toast.custom {
        return el()
            .key(format!("{key}.body.{}", toast.id))
            .child(custom.clone());
    }

    let card = toast.description.is_some();
    let has_icon = toast.status != ToastStatus::Neutral;
    let can_close = toast.close_button.unwrap_or(cfg.close_button) && toast.dismissible;
    let trailing = toast.action.is_some() || toast.cancel.is_some() || can_close;
    let id = toast.id.clone();

    // beUI's Swap: a status or label change crossfades the slot's content —
    // the incoming one rises from 4 pt below under a 2 px blur, the outgoing
    // lifts 4 pt up, both on the 0.2 s SWAP tween.
    let swap = |slot_key: String, child: El| {
        let pose = Transition::offset(0.0, SWAP_TRAVEL)
            .combined(Transition::blur(SWAP_BLUR))
            .combined(Transition::opacity());
        el().key(slot_key)
            .child_exit(pose)
            .child_exit_motion(SWAP)
            .child(child.transition(pose).transition_motion(SWAP, SWAP))
    };

    // The status icon slot (beUI's iconWrap: `size-4 shrink-0`).
    let icon_slot = if has_icon {
        let glyph = status_icon(toast.status, t);
        Some(
            el().key(format!("{key}.icon.{}", toast.id))
                .size(ICON, ICON)
                .shrink_by(0.0)
                .center_y()
                .child(swap(
                    format!("{key}.icon.swap.{}", toast.status.status_key()),
                    glyph,
                )),
        )
    } else {
        None
    };

    // The title (one line, truncates) and the description (two lines).
    let title = swap(
        format!(
            "{key}.title.swap.{}-{}",
            toast.status.status_key(),
            toast.title
        ),
        text(toast.title.clone())
            .key(format!("{key}.title.text.{}", toast.id))
            .font(TITLE)
            .color(t.text)
            .single_line()
            .truncate_fade(),
    );
    let title_slot = el()
        .key(format!("{key}.title.{}", toast.id))
        .min_w(0.0)
        .child(title);

    // The trailing controls (beUI's actions span: cancel, action, close).
    let mut actions = row()
        .key(format!("{key}.actions.{}", toast.id))
        .gap(ACTION_GAP)
        .shrink_by(0.0)
        .center_y();
    if card {
        actions = actions.self_center();
    }
    if let Some(cancel) = &toast.cancel {
        let id_cancel = id.clone();
        let on_action = on_action.clone();
        let on_dismiss = on_dismiss.clone();
        actions = actions.child(
            el().key(format!("{key}.cancel.{}", toast.id))
                .role("button")
                .label(cancel.label.clone())
                .font(BUTTON_FONT)
                .color(t.text_secondary)
                .h(ACTION_H)
                .px(ACTION_PX)
                .radius(ACTION_H / 2.0)
                .center_y()
                .hover_fill(t.hover)
                .on_press(move |s: &mut S| {
                    on_action(
                        s,
                        ToastPress {
                            id: id_cancel.clone(),
                            cancel: true,
                        },
                    );
                    on_dismiss(s, &id_cancel);
                })
                .child(
                    text(cancel.label.clone())
                        .font(BUTTON_FONT)
                        .color(t.text_secondary),
                ),
        );
    }
    if let Some(action) = &toast.action {
        let id_action = id.clone();
        let keeps_open = action.keeps_open;
        let dismissible = toast.dismissible;
        let on_action = on_action.clone();
        let on_dismiss = on_dismiss.clone();
        actions = actions.child(
            el().key(format!("{key}.action.{}", toast.id))
                .role("button")
                .label(action.label.clone())
                .font(BUTTON_FONT)
                .color(t.accent)
                .h(ACTION_H)
                .px(ACTION_PX)
                .radius(ACTION_H / 2.0)
                .center_y()
                .fill(t.accent.alpha(0.10))
                .hover_fill(t.accent.alpha(0.15))
                .on_press(move |s: &mut S| {
                    on_action(
                        s,
                        ToastPress {
                            id: id_action.clone(),
                            cancel: false,
                        },
                    );
                    if !keeps_open && dismissible {
                        on_dismiss(s, &id_action);
                    }
                })
                .child(text(action.label.clone()).font(BUTTON_FONT).color(t.accent)),
        );
    }
    if can_close {
        let id_close = id.clone();
        let on_dismiss = on_dismiss.clone();
        let arm = |key: &'static str, x: f32, y: f32, rad: f32| {
            el().key(key)
                .absolute(x, y)
                .size(9.7, STROKE)
                .radius(0.8)
                .fill(t.text_secondary)
                .rotate(rad)
        };
        actions = actions.child(
            el().key(format!("{key}.close.{}", toast.id))
                .role("button")
                .label("Dismiss toast")
                .size(ACTION_H, ACTION_H)
                .radius(ACTION_H / 2.0)
                .center()
                .hover_fill(t.hover)
                .on_press(move |s: &mut S| on_dismiss(s, &id_close))
                .child(
                    el().key(format!("{key}.close-x.{}", toast.id))
                        .size(CLOSE_X, CLOSE_X)
                        .child(arm("toast-x-a", 2.15, 6.2, std::f32::consts::FRAC_PI_4))
                        .child(arm("toast-x-b", 2.15, 6.2, -std::f32::consts::FRAC_PI_4)),
                ),
        );
    }
    let actions = if trailing { Some(actions) } else { None };

    // The surface (beUI's `toastSurface` + shape + paddings): the page
    // colour with the border doing the separation, rich colors mixing the
    // status tint in.
    let (pl, pr) = match (has_icon, trailing) {
        (true, true) => (PILL_PL_ICON, PILL_PR_TRAILING),
        (true, false) => (PILL_PL_ICON, PILL_PR),
        (false, true) => (PILL_PL, PILL_PR_TRAILING),
        (false, false) => (PILL_PL, PILL_PR),
    };
    let surface = |body: El| {
        body.key(format!("{key}.body.{}", toast.id))
            .fill(surface_fill(toast, rich, t))
            .border(1.0, surface_border(toast, rich, t))
            .radius(shape_radius(toast))
            .max_w(STACK_W)
    };

    if card {
        let (pl, pr) = match (has_icon, trailing) {
            (true, true) => (CARD_PL_ICON, CARD_PR_TRAILING),
            (true, false) => (CARD_PL_ICON, CARD_PR),
            (false, true) => (CARD_PL, CARD_PR_TRAILING),
            (false, false) => (CARD_PL, CARD_PR),
        };
        let mut content = col()
            .key(format!("{key}.content.{}", toast.id))
            .gap(ACTION_GAP)
            .min_w(0.0)
            .grow(1.0)
            .child(title_slot);
        if let Some(description) = &toast.description {
            content = content.child(
                swap(
                    format!(
                        "{key}.desc.swap.{}-{}",
                        toast.status.status_key(),
                        description
                    ),
                    text(description.clone())
                        .key(format!("{key}.desc.{}", toast.id))
                        .font(BODY)
                        .color(t.text_secondary)
                        .max_lines(2),
                )
                .key(format!("{key}.desc.slot.{}", toast.id)),
            );
        }
        let mut body = row()
            .key(format!("{key}.card.{}", toast.id))
            .py(CARD_PY)
            .pl(pl)
            .pr(pr)
            .gap(ROW_GAP)
            .items_start();
        if let Some(icon_slot) = icon_slot {
            body = body.child(icon_slot);
        }
        body = body.child(content);
        if let Some(actions) = actions {
            body = body.child(actions);
        }
        return surface(body);
    }

    let mut body = row()
        .key(format!("{key}.pill.{}", toast.id))
        .h(PILL_H)
        .pl(pl)
        .pr(pr)
        .gap(ROW_GAP)
        .center_y();
    if let Some(icon_slot) = icon_slot {
        body = body.child(icon_slot);
    }
    body = body.child(title_slot);
    if let Some(actions) = actions {
        body = body.child(actions);
    }
    surface(body)
}

/// A short key fragment for a status (beUI's Swap keys on the status).
impl ToastStatus {
    fn status_key(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Info => "info",
            Self::Loading => "loading",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// The surface fill (beUI's `toastSurface`): the page colour, not the gray
/// card fill, with the border doing the separation; rich colors mix the
/// status tint into the page colour, so the surface stays opaque over the
/// back layers behind it.
fn surface_fill(toast: &Toast, rich: bool, t: &BeuiTheme) -> Color {
    if !rich {
        return t.bg;
    }
    match toast.status {
        ToastStatus::Success => t.bg.mix(t.success, 0.12),
        ToastStatus::Info => t.bg.mix(t.accent, 0.10),
        ToastStatus::Warning => t.bg.mix(t.warning, 0.14),
        ToastStatus::Error => t.bg.mix(t.danger, 0.10),
        _ => t.bg,
    }
}

/// The surface border (beUI's `border-border-strong`, tinted when rich).
fn surface_border(toast: &Toast, rich: bool, t: &BeuiTheme) -> Color {
    if !rich {
        return t.card_border;
    }
    match toast.status {
        ToastStatus::Success => t.success.alpha(0.30),
        ToastStatus::Info => t.accent.alpha(0.30),
        ToastStatus::Warning => t.warning.alpha(0.35),
        ToastStatus::Error => t.danger.alpha(0.30),
        _ => t.card_border,
    }
}

/// The pill's corner (beUI's `toastShape`): a full circle for one line,
/// `rounded-2xl` once a description turns it into a card.
fn shape_radius(toast: &Toast) -> f32 {
    if toast.description.is_some() {
        CARD_RADIUS
    } else {
        PILL_H / 2.0
    }
}

/// One status glyph, rebuilt from rings, bars and discs so no font glyphs
/// are involved. Drawn in a 16 × 16 box; the mark is cut in the toast's own
/// surface colour (beUI's `var(--color-background)`), so it reads the same
/// in light and dark.
fn status_icon(status: ToastStatus, t: &BeuiTheme) -> El {
    let mark = t.bg;
    match status {
        ToastStatus::Success => {
            // lucide CheckCircle2 filled: a disc with the check cut out.
            el().key("toast-icon-success")
                .size(ICON, ICON)
                .child(
                    el().key("toast-icon-ring")
                        .absolute(0.0, 0.0)
                        .size(ICON, ICON)
                        .radius(ICON / 2.0)
                        .fill(t.success),
                )
                .child(
                    el().key("toast-icon-check-short")
                        .absolute(3.7, 8.85)
                        .size(3.2, STROKE)
                        .radius(0.8)
                        .fill(mark)
                        .rotate(std::f32::consts::FRAC_PI_4),
                )
                .child(
                    el().key("toast-icon-check-long")
                        .absolute(5.3, 7.35)
                        .size(7.4, STROKE)
                        .radius(0.8)
                        .fill(mark)
                        .rotate(-std::f32::consts::FRAC_PI_4),
                )
        }
        ToastStatus::Error => {
            // lucide XCircle filled: a disc with an exclamation cut out.
            el().key("toast-icon-error")
                .size(ICON, ICON)
                .child(
                    el().key("toast-icon-ring")
                        .absolute(0.0, 0.0)
                        .size(ICON, ICON)
                        .radius(ICON / 2.0)
                        .fill(t.danger),
                )
                .child(
                    el().key("toast-icon-bang")
                        .absolute(7.2, 4.6)
                        .size(STROKE, 4.0)
                        .radius(0.8)
                        .fill(mark),
                )
                .child(
                    el().key("toast-icon-bang-dot")
                        .absolute(7.1, 10.3)
                        .size(1.8, 1.8)
                        .radius(0.9)
                        .fill(mark),
                )
        }
        ToastStatus::Warning => {
            // lucide TriangleAlert filled: the amber shell scanned from the
            // apex down (the apex at (8.0, 1.9), the base 14 pt across at
            // y 13.1), with the exclamation cut out.
            let scan = |i: usize| {
                let y = 2.6 + i as f32 * 1.45;
                let t = ((y - 1.9) / 10.6).clamp(0.0, 1.0);
                let half = t * 6.97;
                let width = (half * 2.0).clamp(1.8, 13.94);
                (8.0 - width / 2.0, y, width)
            };
            let mut shell = el()
                .key("toast-icon-warning")
                .size(ICON, ICON)
                .child(
                    el().key("toast-icon-bang")
                        .absolute(7.2, 5.6)
                        .size(STROKE, 3.4)
                        .radius(0.8)
                        .fill(mark),
                )
                .child(
                    el().key("toast-icon-bang-dot")
                        .absolute(7.1, 10.4)
                        .size(1.8, 1.8)
                        .radius(0.9)
                        .fill(mark),
                );
            for i in 0..8 {
                let (x, y, width) = scan(i);
                shell = shell.child(
                    el().key(format!("toast-icon-scan-{i}"))
                        .absolute(x, y)
                        .size(width, 1.45)
                        .radius(0.72)
                        .fill(t.warning),
                );
            }
            shell
        }
        ToastStatus::Info => {
            // lucide Info filled: a disc with a dot-and-stem cut out.
            el().key("toast-icon-info")
                .size(ICON, ICON)
                .child(
                    el().key("toast-icon-ring")
                        .absolute(0.0, 0.0)
                        .size(ICON, ICON)
                        .radius(ICON / 2.0)
                        .fill(t.accent),
                )
                .child(
                    el().key("toast-icon-dot")
                        .absolute(7.1, 4.0)
                        .size(1.8, 1.8)
                        .radius(0.9)
                        .fill(mark),
                )
                .child(
                    el().key("toast-icon-stem")
                        .absolute(7.2, 7.4)
                        .size(STROKE, 3.8)
                        .radius(0.8)
                        .fill(mark),
                )
        }
        ToastStatus::Loading => {
            // The loader's quarter-arc two-ring spinner: a faint track under
            // an arc that turns (beUI's `animate-spin`).
            let ring = 12.4;
            let r = (ring - 1.8) / 2.0;
            let circumference = core::f32::consts::TAU * r;
            el().key("toast-icon-loading")
                .size(ICON, ICON)
                .child(
                    el().key("toast-icon-track")
                        .absolute(1.8, 1.8)
                        .size(ring, ring)
                        .radius(ring / 2.0)
                        .border(1.8, t.text.alpha(0.15)),
                )
                .child(
                    el().key("toast-icon-arc")
                        .absolute(1.8, 1.8)
                        .size(ring, ring)
                        .radius(ring / 2.0)
                        .border(1.8, t.text)
                        .border_dash(circumference / 4.0, circumference * 3.0 / 4.0)
                        .looping(rune::LoopSpec::rotation(1.0).essential(true)),
                )
        }
        ToastStatus::Neutral => el().key("toast-icon-none").size(0.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use rune::{Cx, El, Env, Runtime, Tx, col};

    use super::*;
    use crate::theme::theme;

    #[derive(Default)]
    struct S {
        toasts: ToastState,
        dismissed: Vec<String>,
        pressed: Vec<(String, bool)>,
    }

    fn poll(s: &mut S, now: f64, _tx: &mut Tx) -> bool {
        s.toasts.tick(now)
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col()
            .size(420.0, 320.0)
            .center()
            .fill(t.bg)
            .child(toast_stack(
                &s.toasts,
                ToastStack::new().key("toasts"),
                |s: &mut S, id| {
                    s.dismissed.push(id.to_string());
                    s.toasts.dismiss(id);
                },
                |s: &mut S, press: ToastPress| s.pressed.push((press.id.clone(), press.cancel)),
                &t,
            ))
    }

    fn runtime(state: S) -> Runtime<S> {
        let mut rt = Runtime::new(
            state,
            view,
            (420.0, 320.0),
            Env {
                system_dark: false,
                scale: 2.0,
            },
        );
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn listed(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        listed(rt, key).unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        rt.presented(key).unwrap().0
    }

    fn drive(rt: &mut Runtime<S>, secs: f64) {
        for _ in 0..(secs * 60.0).ceil() as usize {
            rt.frame(1.0 / 60.0);
        }
    }

    fn push(rt: &mut Runtime<S>, toast: Toast) -> String {
        let id = rt.state.toasts.push(toast);
        rt.frame(1.0 / 60.0);
        id
    }

    #[test]
    fn the_pill_rows_icon_title_description_and_actions() {
        let mut rt = runtime(S::default());
        let _id = push(
            &mut rt,
            Toast::new("Nudge scheduled")
                .id("card")
                .status(ToastStatus::Success)
                .description("Station Eleven gets a ping in 20 minutes.")
                .rich_colors(true)
                .cancel(ToastAction::new("Cancel"))
                .action(ToastAction::new("Undo")),
        );
        let t = theme(false);

        // The description turns the pill into a small card (beUI's
        // `toastShape`), tinted in the status color when rich colors are on.
        let card = info(&rt, "toasts.body.card");
        assert!(
            (card.radius - CARD_RADIUS).abs() < 0.01,
            "rounded-2xl: {}",
            card.radius
        );
        let mixed = t.bg.mix(t.success, 0.12);
        assert_eq!(
            card.fill, mixed,
            "rich colors mix 12% success into the page colour"
        );
        assert_eq!(
            card.border_color,
            Some(t.success.alpha(0.30)),
            "and tints the border 30%"
        );

        // The success glyph is a filled disc with the check cut out in the
        // toast's own surface colour.
        assert!(
            listed(&rt, "toasts.icon.swap.success").is_some(),
            "the icon mounts"
        );
        assert!(
            listed(&rt, "toast-icon-success").is_some(),
            "the disc is drawn in the status color"
        );

        let title = info(&rt, "toasts.title.text.card");
        assert_eq!(title.text.as_deref(), Some("Nudge scheduled"));
        let desc = listed(&rt, "toasts.desc.card");
        assert!(
            desc.is_some_and(|d| {
                d.text.as_deref() == Some("Station Eleven gets a ping in 20 minutes.")
            }),
            "the description reads"
        );

        // The action rides the accent at 10 %, the cancel stays quiet.
        let action = info(&rt, "toasts.action.card");
        assert_eq!(action.label.as_deref(), Some("Undo"));
        assert_eq!(
            action.fill,
            t.accent.alpha(0.10),
            "the action pill is accent/10"
        );
        let cancel = info(&rt, "toasts.cancel.card");
        assert_eq!(cancel.label.as_deref(), Some("Cancel"));
    }

    #[test]
    fn a_plain_toast_is_a_36pt_pill_and_neutral_shows_no_icon() {
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("Link copied").id("plain"));

        let pill = info(&rt, "toasts.body.plain");
        assert!((pill.rect[3] - PILL_H).abs() < 0.5, "h-9: {}", pill.rect[3]);
        assert!((pill.radius - PILL_H / 2.0).abs() < 0.01, "rounded-full");
        assert_eq!(pill.fill, theme(false).bg, "the surface is the page colour");
        assert!(
            listed(&rt, "toasts.icon.plain").is_none(),
            "neutral shows no icon"
        );
        assert!(
            listed(&rt, "toasts.actions.plain").is_none(),
            "no trailing controls"
        );
    }

    #[test]
    fn the_stack_tucks_older_toasts_behind_ghosts_and_fans_out_when_opened() {
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("First"));
        push(&mut rt, Toast::new("Second"));
        push(&mut rt, Toast::new("Third"));
        // The two folded-back fronts play their tucked exits first.
        drive(&mut rt, 0.3);

        // Closed: only the newest row builds, with two ghost layers behind it
        // — lifted TUCK per level and shrunk SHRINK per level.
        assert!(
            listed(&rt, "toasts.row.toast-3").is_some(),
            "the front toast mounts"
        );
        assert!(
            listed(&rt, "toasts.row.toast-2").is_none(),
            "older toasts stay behind"
        );
        let ghost1 = info(&rt, "toasts.ghost.toast-3.1");
        let ghost2 = info(&rt, "toasts.ghost.toast-3.2");
        let front = rect(&rt, "toasts.row.toast-3");
        let g1 = rect(&rt, "toasts.ghost.toast-3.1");
        assert!(
            (g1[1] - (front[1] - TUCK)).abs() < 1.5,
            "layer 1 peeks TUCK above the front: {} vs {}",
            g1[1],
            front[1] - TUCK
        );
        assert!(
            (ghost1.opacity - 1.0).abs() < 0.01,
            "layer 1 reads at full strength"
        );
        assert!((ghost2.opacity - 0.6).abs() < 0.01, "layer 2 dims to 0.6");
        assert!(
            listed(&rt, "toasts.ghost.toast-3.3").is_none(),
            "no third back layer (BACK_LAYERS = 2)"
        );

        // Reading (beUI's hover / focus / tap): the list fans out, newest
        // first, all three toasts mounted a gap apart. The rows glide out
        // from behind the front, so the gap reads once they settle.
        rt.state.toasts.set_opened(true);
        drive(&mut rt, 0.4);
        for id in ["toast-3", "toast-2", "toast-1"] {
            assert!(
                listed(&rt, &format!("toasts.row.{id}")).is_some(),
                "{id} fans out"
            );
        }
        let third = rect(&rt, "toasts.row.toast-3");
        let second = rect(&rt, "toasts.row.toast-2");
        let open_gap = second[1] - (third[1] + third[3]);
        assert!(
            (open_gap - DEFAULT_GAP).abs() < 1.5,
            "the open list gaps by beUI's gap: {}",
            open_gap
        );
    }

    #[test]
    fn a_newer_arrival_folds_the_front_toast_back_tucked() {
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("First"));
        drive(&mut rt, 0.5);

        push(&mut rt, Toast::new("Second"));
        // The previous front folds back tucked behind the newer one while the
        // newcomer rises in from the edge.
        let leaving = listed(&rt, "toasts.row.toast-1").expect("the old front plays its exit");
        assert!(leaving.exiting, "it is listed while it folds back");
        assert!(
            leaving.opacity < 1.0,
            "and fades as it folds: {}",
            leaving.opacity
        );
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "it unmounts after the exit"
        );
        assert!(
            listed(&rt, "toasts.row.toast-2").is_some(),
            "the newcomer holds the front"
        );
        assert!(
            listed(&rt, "toasts.ghost.toast-2.1").is_some(),
            "a ghost appears behind it"
        );
    }

    #[test]
    fn countdowns_expire_toasts_and_hold_while_the_stack_is_read() {
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("Link copied"));

        drive(&mut rt, 3.5);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_some(),
            "still showing at 3.5 s"
        );
        drive(&mut rt, 1.0);
        assert!(listed(&rt, "toasts.row.toast-1").is_none(), "gone past 4 s");
        assert_eq!(
            rt.state.toasts.take_expired(),
            vec!["toast-1".to_string()],
            "beUI's onAutoClose edge reports the id"
        );
        assert!(
            rt.state.toasts.take_expired().is_empty(),
            "the edge is once per toast"
        );

        // Reading holds the countdown: six seconds open, the toast stays.
        push(&mut rt, Toast::new("Link copied"));
        rt.state.toasts.set_opened(true);
        drive(&mut rt, 6.0);
        assert!(
            listed(&rt, "toasts.row.toast-2").is_some(),
            "the countdown holds while read"
        );

        // The 120 ms collapse grace still holds it right after the stack
        // closes, and the countdown runs again once the grace passes.
        rt.state.toasts.set_opened(false);
        drive(&mut rt, 0.05);
        drive(&mut rt, 4.2);
        assert!(
            listed(&rt, "toasts.row.toast-2").is_none(),
            "it expires once unread"
        );
    }

    #[test]
    fn loading_never_times_out_and_a_settle_starts_a_fresh_countdown() {
        let mut rt = runtime(S::default());
        push(
            &mut rt,
            Toast::new("Deploying…").status(ToastStatus::Loading),
        );
        assert!(
            listed(&rt, "toast-icon-loading").is_some(),
            "the spinner mounts"
        );

        drive(&mut rt, 10.0);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_some(),
            "a loading toast never times out"
        );

        rt.state.toasts.set_status("toast-1", ToastStatus::Success);
        rt.frame(1.0 / 60.0);
        assert!(
            listed(&rt, "toast-icon-success").is_some(),
            "the settled glyph crossfades in"
        );

        // The settle starts a fresh full countdown, not the elapsed one.
        drive(&mut rt, 3.5);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_some(),
            "still showing at 3.5 s after settle"
        );
        drive(&mut rt, 1.0);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "gone at the fresh 4 s mark"
        );
    }

    #[test]
    fn an_update_keeps_its_countdown_and_a_new_duration_resets_it() {
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("Uploading").duration(4.0));
        drive(&mut rt, 2.0);

        // beUI's upsert: an update keeps its countdown unless it sets a new
        // duration.
        rt.state.toasts.set_title("toast-1", "Uploading 50%");
        rt.frame(1.0 / 60.0);
        drive(&mut rt, 1.6);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_some(),
            "still showing: the update kept it"
        );
        drive(&mut rt, 1.2);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "expired at the original 4 s"
        );

        // A new duration restarts the whole timer.
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("Uploading").duration(8.0));
        drive(&mut rt, 4.0);
        rt.state
            .toasts
            .push(Toast::new("Uploading 50%").id("toast-1").duration(8.0));
        rt.frame(1.0 / 60.0);
        drive(&mut rt, 6.0);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_some(),
            "the reset countdown still runs"
        );
        drive(&mut rt, 2.2);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "and expires 8 s after the reset"
        );
    }

    #[test]
    fn swiping_past_the_threshold_arms_the_fling_and_dismisses() {
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("Link copied"));
        let (x0, y0) = {
            let pill = rect(&rt, "toasts.body.toast-1");
            (pill[0] + pill[2] / 2.0, pill[1] + pill[3] / 2.0)
        };

        // A slow, deliberate swipe left, well past beUI's 48 pt at the pill
        // itself (the follow rides the elastic, the release test reads the
        // pointer travel).
        rt.pointer_down(x0, y0);
        for i in 1..=16 {
            rt.pointer_move(x0 - i as f32 * 4.0, y0);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x0 - 64.0, y0);
        rt.frame(1.0 / 60.0);

        assert!(
            rt.state.dismissed.contains(&"toast-1".to_string()),
            "beUI's onDismiss fires for the swiped toast"
        );
        // The retired toast builds one more frame with the fling armed as its
        // removal, the tick drops it, and the exit carries it out.
        rt.frame(1.0 / 60.0);
        let leaving = listed(&rt, "toasts.row.toast-1").expect("the toast plays its exit");
        assert!(leaving.exiting, "it is listed while the fling plays");
        drive(&mut rt, 0.8);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "and unmounts flung out"
        );

        // A swipe that stays under the thresholds keeps the toast.
        push(&mut rt, Toast::new("Link copied"));
        let (x0, y0) = {
            let pill = rect(&rt, "toasts.body.toast-2");
            (pill[0] + pill[2] / 2.0, pill[1] + pill[3] / 2.0)
        };
        rt.pointer_down(x0, y0);
        for i in 1..=4 {
            rt.pointer_move(x0 - i as f32 * 4.0, y0);
            rt.frame(1.0 / 60.0);
        }
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x0 - 16.0, y0);
        drive(&mut rt, 0.5);
        assert!(
            listed(&rt, "toasts.row.toast-2").is_some(),
            "16 pt at rest stays under the 48 pt / 500 pt/s release test"
        );
        assert!(rt.state.dismissed.len() == 1, "no dismissal fired");
    }

    #[test]
    fn actions_close_or_keep_the_toast_and_cancel_always_closes() {
        let mut rt = runtime(S::default());
        push(
            &mut rt,
            Toast::new("Deployed").action(ToastAction::new("Undo")),
        );

        let (x, y) = rt
            .find("toasts.action.toast-1")
            .expect("the action is pressable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.pressed,
            vec![("toast-1".to_string(), false)],
            "beUI's onClick(toast) reports the action"
        );
        drive(&mut rt, 0.8);
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "the action closed the toast"
        );

        // keeps_open is beUI's preventDefault: the press lands, the toast
        // stays.
        push(
            &mut rt,
            Toast::new("Deployed").action(ToastAction::new("Undo").keeps_open(true)),
        );
        let (x, y) = rt.find("toasts.action.toast-2").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        drive(&mut rt, 0.4);
        assert!(
            listed(&rt, "toasts.row.toast-2").is_some(),
            "the toast stays open"
        );

        // The cancel pill always closes.
        push(
            &mut rt,
            Toast::new("Deployed").cancel(ToastAction::new("Cancel")),
        );
        let (x, y) = rt.find("toasts.cancel.toast-3").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        drive(&mut rt, 0.8);
        assert_eq!(
            rt.state.pressed.last(),
            Some(&("toast-3".to_string(), true)),
            "the cancel press reports too"
        );
        assert!(
            listed(&rt, "toasts.row.toast-3").is_none(),
            "and closes the toast"
        );
    }

    #[test]
    fn the_live_region_reads_every_toast_and_the_close_control_dismisses() {
        let mut rt = runtime(S::default());
        push(
            &mut rt,
            Toast::new("Saved").description("All changes stored."),
        );
        push(&mut rt, Toast::new("Link copied"));

        let live = info(&rt, "toasts.live.text");
        let text = live.text.unwrap_or_default();
        assert!(
            text.contains("Link copied"),
            "the newest toast reads: {text}"
        );
        assert!(text.contains("Saved"), "the tucked toast reads too");

        // The close control is the stack's closeButton knob.
        let mut rt = runtime(S::default());
        push(&mut rt, Toast::new("Link copied").close_button(true));
        let close = info(&rt, "toasts.close.toast-1");
        assert_eq!(close.role, "button");
        assert_eq!(close.label.as_deref(), Some("Dismiss toast"));
        let (x, y) = rt.find("toasts.close.toast-1").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        drive(&mut rt, 0.8);
        assert!(
            rt.state.dismissed.contains(&"toast-1".to_string()),
            "the close dismisses"
        );
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "and the toast folds away"
        );
    }

    #[test]
    fn the_limit_drops_the_oldest_toast_when_a_newer_one_arrives() {
        let mut rt = runtime(S {
            toasts: ToastState::new().limit(2),
            ..S::default()
        });
        push(&mut rt, Toast::new("First"));
        push(&mut rt, Toast::new("Second"));
        drive(&mut rt, 0.3);

        push(&mut rt, Toast::new("Third"));
        drive(&mut rt, 0.6);
        assert!(
            listed(&rt, "toasts.row.toast-3").is_some(),
            "the newcomer holds the front"
        );
        assert!(
            listed(&rt, "toasts.row.toast-1").is_none(),
            "the oldest dropped off"
        );
        assert!(
            listed(&rt, "toasts.row.toast-2").is_none(),
            "the closed stack shows only the front"
        );
        assert_eq!(
            rt.state.toasts.toasts().len(),
            2,
            "the store keeps the limit's worth"
        );
    }

    #[test]
    fn a_top_stack_rises_in_from_above_and_swipes_allow_up() {
        fn view_top(s: &S, _: &mut Cx<S>) -> El {
            let t = theme(false);
            col()
                .size(420.0, 320.0)
                .center()
                .fill(t.bg)
                .child(toast_stack(
                    &s.toasts,
                    ToastStack::new()
                        .key("toasts")
                        .position(ToastPosition::TopCenter),
                    |s: &mut S, id| {
                        s.dismissed.push(id.to_string());
                        s.toasts.dismiss(id);
                    },
                    |s: &mut S, press: ToastPress| s.pressed.push((press.id.clone(), press.cancel)),
                    &t,
                ))
        }

        let mut rt = Runtime::new(
            S {
                toasts: ToastState::new().from_top(),
                ..S::default()
            },
            view_top,
            (420.0, 320.0),
            Env {
                system_dark: false,
                scale: 2.0,
            },
        );
        rt.poll = Some(poll);
        rt.frame(0.0);
        push(&mut rt, Toast::new("Up top").id("top"));
        assert!(listed(&rt, "toasts.row.top").is_some(), "the toast mounts");

        // A vertical swipe toward the anchored edge dismisses: up, past the
        // threshold.
        let (x0, y0) = {
            let pill = rect(&rt, "toasts.body.top");
            (pill[0] + pill[2] / 2.0, pill[1] + pill[3] / 2.0)
        };
        rt.pointer_down(x0, y0);
        for i in 1..=16 {
            rt.pointer_move(x0, y0 - i as f32 * 4.0);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x0, y0 - 64.0);
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state.dismissed.contains(&"top".to_string()),
            "the edge swipe dismisses on a top stack"
        );
    }
}
