//! The beUI `Sortable List` (beui.dev's motion/sortable-stack), ported from
//! React + Motion to Rune element builders.
//!
//! beUI ships a composable reorder list: a `SortableList` root owns the item
//! order and the undo bookkeeping, a `SortableListGroup` is the
//! `Reorder.Group` (`axis="y"`, values = the ids), each `SortableListItem` is
//! a `Reorder.Item` that only drags from its `SortableListHandle`
//! (`dragListener={false}` + `useDragControls`), the other rows glide to their
//! new slots on beUI's [`SPRING_LAYOUT`](`crate::motion::SPRING_LAYOUT`)
//! (`layout="position"` + that same spring as the transition), the dragged
//! row lifts (`whileDrag { scale: 1.025 }` + `shadow-lg`), and the handle is
//! also the keyboard surface — ArrowUp/ArrowDown move a row one slot, Home
//! and End jump to the edges, every move lands in a polite live region
//! ("Collect references moved to position 2 of 4."), and one `SortableListUndo`
//! pill restores the last order.
//!
//! The structural change the two runtimes force is the store, and it is the
//! toast port's caller-clock answer: beUI's root keeps `items` in React state
//! with `onItemsChange` publishing every new order, while Rune's builders are
//! pure functions of caller state — so the order, the undo snapshot, the
//! announcement and the drag id all live in a caller-owned
//! [`SortableState`]. The builder's callbacks deliver beUI's four change
//! paths as one [`SortableMsg`] stream the caller routes back into the state
//! (and into their own item list): a mid-drag [`SortableMsg::Order`] (beUI's
//! `onReorder`), a keyboard [`SortableMsg::KeyMove`] (beUI's `move(id,
//! direction)`), a [`SortableMsg::DragEnd`] (beUI's `finishDrag` — the undo
//! snapshot comes from `beginDrag`'s id list) and an [`SortableMsg::Undo`].
//!
//! The shuffle itself rides two Rune lanes. The rows sit keyed by id in one
//! gap-8 column, so a reorder is a keyed move: each staying row carries
//! [`.motion(SPRING_LAYOUT)`](`El::motion`) and glides to its new slot the
//! way beUI's `layout="position"` rows do. The dragged row follows the
//! pointer through the toast swipe's smoothed [`Live`] offset lane — beUI's
//! `Reorder.Item` tracks the pointer 1:1 along the axis, and Rune's smoothed
//! live binding tracks within a frame or two and glides home on a release,
//! which is beUI's `dragConstraints { 0, 0 }` spring-back for free. The
//! dragged row's layout spring is dropped while it drags ([`Spring::NONE`],
//! `DragStart` rebuilds it that way — Motion also disables layout animation
//! on the dragged item), because its slot changes mid-drag and the offset
//! re-bases on every swap. The swap test is beUI's `Reorder.Group` read: the
//! dragged row's *centre* passing the neighbour slot's centre. Slot geometry
//! comes from an [`El::on_layout_any`] heights lane (the marquee's feedback
//! idiom) feeding a shared cell — equal-height rows are exact, uneven rows
//! re-base the offset on each swap by the slot-top delta, so the row stays
//! under the pointer regardless. The lift (`whileDrag` 1.025) rides an
//! [`El::live_scale`] lane; it pops at once where Motion tweens it.
//!
//! Everything else carries verbatim: the row shell (`rounded-2xl border
//! border-border bg-background p-3`, `gap-3`, `space-y-2` between rows), the
//! 36 pt round handle with the two-column grip dots (lucide `GripVertical`),
//! grab cursor, `bg-muted` hover and the 40 % disabled wash, the keyboard
//! map, the undo pill (`mt-4 px-2 py-1 text-xs rounded-full` with a lucide
//! `Undo2` glyph, disabled until the last order differs from the current one,
//! refocusing the first moved handle after a restore — beUI's `pendingFocus`
//! through [`Tx::focus`]), and the two announcements
//! ("{item} moved to position {position} of {total}." and "Previous order
//! restored.") on a polite live region.
//!
//! Deferred from beUI's API with a note: the controlled/uncontrolled
//! `items` split collapses into the caller's own store (`SortableState` *is*
//! the order; feed it with [`SortableState::set_order`] and mirror it into
//! your item list from the same message); `getItemLabel` becomes
//! [`SortableState::set_labels`] (the caller maps their items to (id, label)
//! pairs); `aria-posinset` / `aria-setsize` and the handle's
//! `aria-describedby` instructions reference have no Rune a11y knobs (the
//! instructions paragraph is pinned zero-size and the handle carries the
//! "Reorder {item}" label); the handle's `hover:text-foreground` and the
//! grabbing cursor mid-drag have no build-time lane (the hover wash and the
//! grab cursor carry the read, as the action swap's ghost variant noted);
//! Motion tweens the `whileDrag` scale where the port's live lane pops it;
//! and the row heights for the shuffle read come from the layout lane, so
//! the very first drag frame before layout runs falls back to the
//! equal-height estimate until the lane feeds.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use rune::tok::type_;
use rune::{
    Color, Cursor, Drag, El, Key, Live, LiveRegion, Mods, Phase, Shadow, Spring, TextStyle, Tx,
    col, el, row, text,
};

use crate::motion::SPRING_LAYOUT;
use crate::theme::BeuiTheme;

type OnMsg<S> = Rc<dyn Fn(&mut S, SortableMsg) + 'static>;
type RowContent = Rc<dyn Fn(usize, &str) -> El + 'static>;

// ── beUI's constants, verbatim ──────────────────────────────────────────────

/// Space between rows (`space-y-2`).
const GAP: f32 = 8.0;
/// Row corner radius (`rounded-2xl`).
const ROW_RADIUS: f32 = 16.0;
/// Row padding (`p-3`).
const ROW_PADDING: f32 = 12.0;
/// Gap inside a row (`gap-3`).
const ROW_GAP: f32 = 12.0;
/// The handle button (`size-9`, `rounded-full`).
const HANDLE: f32 = 36.0;
/// The grip dots (lucide `GripVertical`).
const GRIP_DOT: f32 = 2.2;
/// The lift while dragging (beUI's `whileDrag { scale: 1.025 }`).
const WHILE_DRAG: f32 = 1.025;
/// Row height estimate before the layout lane feeds (`p-3` around the 40 pt
/// demo disc) — the shuffle's fallback geometry.
const EST_ROW_H: f32 = 64.0;
/// The list's width (`max-w-md`).
const LIST_W: f32 = 448.0;
/// The undo pill (`px-2 py-1`, `gap-1.5`, lucide `Undo2` at 13, `mt-4`).
const UNDO_PX: f32 = 8.0;
const UNDO_PY: f32 = 4.0;
const UNDO_GAP: f32 = 6.0;
const UNDO_ICON: f32 = 13.0;
const UNDO_MT: f32 = 16.0;
/// Stroke of the drawn glyphs (the undo arrow's bars).
const STROKE: f32 = 1.7;
/// The drag shadow (beUI's `shadow-lg` — Rune's [`Shadow`] carries spread +
/// colour here, so the soft blur reads as a hairline elevation ring).
const SHADOW_SPREAD: f32 = 1.0;
/// The drag follow's spring: fast enough that the row tracks the pointer
/// within a frame or two, springy enough that a release glides home the way
/// beUI's `dragConstraints { 0, 0 }` springs back (the toast swipe's lane).
const FOLLOW: Spring = Spring::smooth(0.08, 0.0);

/// beUI's announcement defaults (sortable-list.tsx `sortableListMessages`).
const DEFAULT_LABEL: &str = "Sortable items";
const DEFAULT_INSTRUCTIONS: &str = "Drag a handle to reorder. With a handle focused, use Up and Down to move, Home and End to move to the edges.";
const DEFAULT_MOVED: &str = "{item} moved to position {position} of {total}.";
const DEFAULT_RESTORED: &str = "Previous order restored.";
const DEFAULT_REORDER: &str = "Reorder {item}";
const DEFAULT_UNDO: &str = "Undo reorder";

/// Row and pill copy (`text-sm font-medium` rows are the caller's; the undo
/// label is `text-xs`).
const UNDO_FONT: TextStyle = TextStyle {
    size: 12.0,
    weight: 400.0,
    line_height: 16.0,
    tracking: 0.0,
    ..type_::BODY
};

// ── the change messages ─────────────────────────────────────────────────────

/// A keyboard move on a handle (beUI's `move(id, direction)` — `-1 | 1 |
/// "first" | "last"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveDirection {
    /// One slot up (beUI's `-1` / ArrowUp).
    Up,
    /// One slot down (beUI's `1` / ArrowDown).
    Down,
    /// To the first slot (beUI's `"first"` / Home).
    First,
    /// To the last slot (beUI's `"last"` / End).
    Last,
}

/// The sortable's change stream — beUI's four paths folded into one callback
/// the caller routes into [`SortableState`] (and their own item list).
pub enum SortableMsg {
    /// The drag crossed a neighbour: apply the full next order now (beUI's
    /// `onReorder`). The caller calls [`SortableState::set_order`] and
    /// re-orders their items to match.
    Order(Vec<String>),
    /// A handle grabbed the pointer (beUI's `onDragStart` → `beginDrag`).
    /// The caller calls [`SortableState::begin_drag`].
    DragStart { id: String },
    /// A drag released and changed the order (beUI's `onDragEnd` →
    /// `finishDrag`): the id list from the drag's start rides along for the
    /// undo snapshot. The caller calls [`SortableState::end_drag`].
    DragEnd { id: String, before: Vec<String> },
    /// A keyboard move on a handle (beUI's ArrowUp/ArrowDown/Home/End →
    /// `move`). The caller calls [`SortableState::move_item`].
    KeyMove { id: String, dir: MoveDirection },
    /// The undo pill pressed (beUI's `SortableListUndo`). The caller calls
    /// [`SortableState::undo`].
    Undo,
}

// ── the store ───────────────────────────────────────────────────────────────

/// The drag session a handle armed (beUI's `useDragControls` run plus the
/// `beginDrag` snapshot).
struct DragRun {
    id: String,
    /// The slot it occupies in the mirror right now.
    cur_index: usize,
    /// The pointer's travel from the drag start (`Drag::dy`).
    dy: f32,
    /// Slot-top travel accumulated across swaps, so
    /// `dy − base` is the row's offset from its *current* slot.
    base: f32,
    /// The id order when the drag began (beUI's `beginDrag` snapshot).
    before: Vec<String>,
}

/// Flags and lanes shared with the element handlers (they capture an
/// [`Arc`] clone) — the labels, the measured row heights, the follow/scale
/// lives and the live drag session.
struct SortableShared {
    disabled: bool,
    reduce: bool,
    /// The announcement templates, published from the config each build.
    moved_tpl: String,
    restored_tpl: String,
    /// Item labels for the announcements (beUI's `getItemLabel` map).
    labels: HashMap<String, String>,
    /// Measured row heights (`rect[3]` from the [`El::on_layout_any`] lane).
    heights: HashMap<String, f32>,
    /// One follow offset per row id, bound as [`El::live_offset`].
    follow_lives: HashMap<String, Live<[f32; 2]>>,
    /// One lift scale per row id, bound as [`El::live_scale`].
    scale_lives: HashMap<String, Live<f32>>,
    /// The id order the drag handlers mutate between swaps (published from
    /// the state each build).
    ids_mirror: Vec<String>,
    /// The live drag session, owned by the handle's [`El::on_drag`].
    drag: Option<DragRun>,
    /// The handle to refocus after an undo (beUI's `pendingFocus`).
    pending_focus: Option<String>,
}

impl Default for SortableShared {
    fn default() -> Self {
        SortableShared {
            disabled: false,
            reduce: false,
            moved_tpl: DEFAULT_MOVED.to_string(),
            restored_tpl: DEFAULT_RESTORED.to_string(),
            labels: HashMap::new(),
            heights: HashMap::new(),
            follow_lives: HashMap::new(),
            scale_lives: HashMap::new(),
            ids_mirror: Vec::new(),
            drag: None,
            pending_focus: None,
        }
    }
}

/// The beUI `SortableList` root's store — the item order, the undo snapshot
/// and the announcements. Own it in your state, route the builder's
/// [`SortableMsg`] stream back into it, and build the list with
/// [`sortable_list`]:
///
/// ```rust,ignore
/// struct App { tasks: Vec<Task>, list: SortableState }
///
/// fn view(_: &App, _: &mut Cx<App>) -> El {
///     sortable_list(
///         &s.list,
///         SortableList::new(),
///         |s: &mut App, msg| match msg {
///             SortableMsg::Order(next) => {
///                 s.list.set_order(next.clone());
///                 s.tasks.sort_by_ids(&next);
///             }
///             SortableMsg::DragStart { id } => s.list.begin_drag(&id),
///             SortableMsg::DragEnd { id, before } => s.list.end_drag(&id, before),
///             SortableMsg::KeyMove { id, dir } => {
///                 s.list.move_item(&id, dir);
///                 s.tasks.sort_by_ids(s.list.ids());
///             }
///             SortableMsg::Undo => {
///                 s.list.undo();
///                 s.tasks.sort_by_ids(s.list.ids());
///             }
///         },
///         |index, id| task_row(index, id),
///         &t,
///     )
/// }
/// ```
pub struct SortableState {
    /// The current order (beUI's `ids`).
    ids: Vec<String>,
    /// The last order an undo can restore (beUI's `previous`).
    previous: Option<Vec<String>>,
    /// The live region's text (beUI's `announcement`).
    announcement: String,
    /// The row being dragged (beUI's per-item `dragging` flag).
    drag_id: Option<String>,
    /// beUI's `disabled` — dragging, key moves and undo all stop.
    disabled: bool,
    /// Flags and lanes shared with the element handlers.
    shared: Arc<Mutex<SortableShared>>,
}

impl Default for SortableState {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl SortableState {
    /// A store over the given order — the ids of the caller's items, unique
    /// (beUI throws on duplicates; here duplicates silently break the
    /// shuffle's bookkeeping, so keep them unique).
    pub fn new(ids: Vec<String>) -> SortableState {
        let shared = SortableShared {
            ids_mirror: ids.clone(),
            ..Default::default()
        };
        SortableState {
            ids,
            previous: None,
            announcement: String::new(),
            drag_id: None,
            disabled: false,
            shared: Arc::new(Mutex::new(shared)),
        }
    }

    /// Turns dragging, key moves and undo off (beUI's `disabled`).
    pub fn disabled(mut self, yes: bool) -> SortableState {
        self.disabled = yes;
        self.lock().disabled = yes;
        self
    }

    /// The current order, oldest slot first.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// Whether the list is disabled.
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// Which row is being dragged right now, if any.
    pub fn dragging(&self) -> Option<&str> {
        self.drag_id.as_deref()
    }

    /// The live region's text (beUI's `announcement`).
    pub fn announcement(&self) -> &str {
        &self.announcement
    }

    /// Feeds the announcement labels — beUI's `getItemLabel` as (id, label)
    /// pairs. Labels missing from the map fall back to the id.
    pub fn set_labels(&self, labels: impl IntoIterator<Item = (String, String)>) {
        self.lock().labels = labels.into_iter().collect();
    }

    /// A row's announcement label (beUI's `labels.get(id)`).
    pub fn label_of(&self, id: &str) -> Option<String> {
        self.lock().labels.get(id).cloned()
    }

    /// Applies a full permutation (beUI's `reorder` — it only publishes when
    /// the next ids are exactly the current ones reshuffled). Returns
    /// whether it applied.
    pub fn set_order(&mut self, next: Vec<String>) -> bool {
        let unique = {
            let mut seen = next.clone();
            seen.sort();
            seen.dedup();
            seen.len() == next.len()
        };
        if !unique || next.len() != self.ids.len() || next.iter().any(|id| !self.ids.contains(id)) {
            return false;
        }
        self.ids = next;
        self.validate_previous();
        true
    }

    /// Marks a handle's drag begun (beUI's `beginDrag` + the row's
    /// `dragging` flag).
    pub fn begin_drag(&mut self, id: &str) {
        self.drag_id = Some(id.to_string());
    }

    /// Closes a drag: the dragged row stops lifting, and when the order
    /// changed the start snapshot becomes the undo target with beUI's moved
    /// announcement (beUI's `finishDrag`).
    pub fn end_drag(&mut self, id: &str, before: Vec<String>) {
        self.drag_id = None;
        let changed = before.len() == self.ids.len()
            && before.iter().zip(self.ids.iter()).any(|(a, b)| a != b);
        if changed {
            let at = self.ids.iter().position(|x| x == id).unwrap_or(0);
            self.previous = Some(before);
            self.announcement = self.format_moved(id, at);
        }
    }

    /// Splices one row to another slot (beUI's `move(id, direction)`): the
    /// start order becomes the undo target and the move lands in the live
    /// region. Returns whether it moved.
    pub fn move_item(&mut self, id: &str, dir: MoveDirection) -> bool {
        if self.disabled {
            return false;
        }
        let Some(from) = self.ids.iter().position(|x| x == id) else {
            return false;
        };
        let to = match dir {
            MoveDirection::First => 0,
            MoveDirection::Last => self.ids.len() - 1,
            MoveDirection::Up => match from.checked_sub(1) {
                Some(i) => i,
                None => return false,
            },
            MoveDirection::Down => {
                if from + 1 >= self.ids.len() {
                    return false;
                }
                from + 1
            }
        };
        if to == from {
            return false;
        }
        let before = self.ids.clone();
        let item = self.ids.remove(from);
        self.ids.insert(to, item);
        self.previous = Some(before);
        self.announcement = self.format_moved(id, to);
        true
    }

    /// Whether the undo pill lights up (beUI's `canUndo`: the snapshot holds
    /// the same ids and differs somewhere).
    pub fn can_undo(&self) -> bool {
        let Some(previous) = &self.previous else {
            return false;
        };
        previous.len() == self.ids.len()
            && previous.iter().all(|id| self.ids.contains(id))
            && previous.iter().zip(self.ids.iter()).any(|(a, b)| a != b)
    }

    /// Restores the last order (beUI's `undo`): the announcement becomes
    /// beUI's restored line and the first moved handle is queued to
    /// refocus (beUI's `pendingFocus` — the undo pill's press consumes it).
    /// Returns whether it restored.
    pub fn undo(&mut self) -> bool {
        if self.disabled || !self.can_undo() {
            return false;
        }
        let previous = self.previous.take().unwrap();
        let focus_id = previous
            .iter()
            .zip(self.ids.iter())
            .find(|(a, b)| a != b)
            .map(|(a, _)| a.clone())
            .unwrap_or_else(|| previous[0].clone());
        self.ids = previous;
        let restored = {
            let mut shared = self.lock();
            shared.pending_focus = Some(focus_id);
            shared.restored_tpl.clone()
        };
        self.announcement = restored;
        true
    }

    /// Drops the queued refocus handle key, if any (beUI's `pendingFocus`
    /// consumption).
    pub fn take_pending_focus(&self) -> Option<String> {
        self.lock().pending_focus.take()
    }

    /// Drops the undo target when the item set changed underneath it
    /// (beUI's render-time `previous` reset).
    fn validate_previous(&mut self) {
        if let Some(previous) = &self.previous
            && (previous.len() != self.ids.len()
                || previous.iter().any(|id| !self.ids.contains(id)))
        {
            self.previous = None;
        }
    }

    /// beUI's `t("moved", { item, position, total })`.
    fn format_moved(&self, id: &str, at: usize) -> String {
        let shared = self.lock();
        let label = shared
            .labels
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_string());
        fill(&shared.moved_tpl, &label, at, self.ids.len())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SortableShared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The follow offset a row binds while it drags (its
    /// [`El::live_offset`]); created on demand.
    fn follow_live(&self, id: &str) -> Live<[f32; 2]> {
        self.lock()
            .follow_lives
            .entry(id.to_string())
            .or_insert_with(|| Live::new([0.0, 0.0]))
            .clone()
    }

    /// The lift scale a row binds (its [`El::live_scale`]); created on
    /// demand.
    fn scale_live(&self, id: &str) -> Live<f32> {
        self.lock()
            .scale_lives
            .entry(id.to_string())
            .or_insert_with(|| Live::new(1.0))
            .clone()
    }
}

/// beUI's template fill: `{item}`, `{position}` (1-based) and `{total}`.
fn fill(template: &str, item: &str, position: usize, total: usize) -> String {
    template
        .replace("{item}", item)
        .replace("{position}", &(position + 1).to_string())
        .replace("{total}", &total.to_string())
}

/// Slot geometry from the mirror and the measured heights: each slot's top
/// and its row's centre, cumulative down the column.
fn geometry(shared: &SortableShared) -> (Vec<f32>, Vec<f32>) {
    let count = shared.ids_mirror.len();
    let mut tops = Vec::with_capacity(count);
    let mut centers = Vec::with_capacity(count);
    let mut y = 0.0;
    for id in &shared.ids_mirror {
        let h = shared.heights.get(id).copied().unwrap_or(EST_ROW_H);
        tops.push(y);
        centers.push(y + h * 0.5);
        y += h + GAP;
    }
    (tops, centers)
}

// ── the config ──────────────────────────────────────────────────────────────

/// The sortable list's knobs (beUI's `label` / `labels` / `showUndo` /
/// `className` props, plus the port's reduce-motion wire).
#[derive(Clone, Debug)]
pub struct SortableList {
    /// The element key prefix.
    key: String,
    /// The list's width (`max-w-md`).
    width: f32,
    /// Space between rows (beUI's `space-y-2`).
    gap: f32,
    /// Accessible name for the group (beUI's `label`).
    label: String,
    /// The sr-only instructions paragraph (beUI's `instructions`).
    instructions: String,
    /// The moved announcement (beUI's `moved`).
    moved: String,
    /// The restored announcement (beUI's `restored`).
    restored: String,
    /// The handle's label (beUI's `reorder`).
    reorder: String,
    /// The undo pill's label (beUI's `undo`).
    undo: String,
    /// Shows the automatic undo pill (beUI's `showUndo`).
    show_undo: bool,
    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell: the glide drops to [`Spring::NONE`] and the lift stays home.
    reduce_motion: bool,
}

impl Default for SortableList {
    fn default() -> Self {
        Self::new()
    }
}

impl SortableList {
    /// beUI's defaults: a 448 pt list, 8 pt gaps, the English message set,
    /// the undo pill on.
    pub fn new() -> SortableList {
        SortableList {
            key: "sortable".to_string(),
            width: LIST_W,
            gap: GAP,
            label: DEFAULT_LABEL.to_string(),
            instructions: DEFAULT_INSTRUCTIONS.to_string(),
            moved: DEFAULT_MOVED.to_string(),
            restored: DEFAULT_RESTORED.to_string(),
            reorder: DEFAULT_REORDER.to_string(),
            undo: DEFAULT_UNDO.to_string(),
            show_undo: true,
            reduce_motion: false,
        }
    }

    /// Sets the element key prefix.
    pub fn key(mut self, key: impl Into<String>) -> SortableList {
        self.key = key.into();
        self
    }

    /// Sets the list's width in pt (beUI's `max-w-md` default is 448).
    pub fn width(mut self, pts: f32) -> SortableList {
        self.width = pts;
        self
    }

    /// Sets the space between rows in pt (beUI's `space-y-2` default is 8).
    pub fn gap(mut self, pts: f32) -> SortableList {
        self.gap = pts;
        self
    }

    /// Sets the group's accessible name (beUI's `label`).
    pub fn label(mut self, label: impl Into<String>) -> SortableList {
        self.label = label.into();
        self
    }

    /// Overrides the instructions paragraph (beUI's `labels.instructions`).
    pub fn instructions(mut self, text: impl Into<String>) -> SortableList {
        self.instructions = text.into();
        self
    }

    /// Overrides the moved announcement (beUI's `labels.moved`).
    pub fn moved_text(mut self, text: impl Into<String>) -> SortableList {
        self.moved = text.into();
        self
    }

    /// Overrides the restored announcement (beUI's `labels.restored`).
    pub fn restored_text(mut self, text: impl Into<String>) -> SortableList {
        self.restored = text.into();
        self
    }

    /// Overrides the handle's label template (beUI's `labels.reorder`).
    pub fn reorder_text(mut self, text: impl Into<String>) -> SortableList {
        self.reorder = text.into();
        self
    }

    /// Overrides the undo pill's label (beUI's `labels.undo`).
    pub fn undo_text(mut self, text: impl Into<String>) -> SortableList {
        self.undo = text.into();
        self
    }

    /// Shows or hides the automatic undo pill (beUI's `showUndo`).
    pub fn show_undo(mut self, yes: bool) -> SortableList {
        self.show_undo = yes;
        self
    }

    /// beUI's `useReducedMotion` branch. Wire the system flag from your
    /// shell.
    pub fn reduce_motion(mut self, yes: bool) -> SortableList {
        self.reduce_motion = yes;
        self
    }
}

// ── the builders ────────────────────────────────────────────────────────────

/// Renders a beUI sortable list from the caller's [`SortableState`]: the
/// pinned instructions paragraph, the gap-8 group of keyed rows, the undo
/// pill and the polite live region. The `row` closure is beUI's
/// `renderItem` — it receives each row's index and id and returns the row's
/// content (the handle is the port's own).
///
/// ```rust,ignore
/// sortable_list(
///     &s.list,
///     SortableList::new(),
///     |s: &mut App, msg| { /* route into s.list + your items */ },
///     |index, id| task_row(index, id),
///     &t,
/// )
/// ```
pub fn sortable_list<S: 'static>(
    state: &SortableState,
    cfg: SortableList,
    on_msg: impl Fn(&mut S, SortableMsg) + 'static,
    row: impl Fn(usize, &str) -> El + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let on_msg: OnMsg<S> = Rc::new(on_msg);
    let content: RowContent = Rc::new(row);
    let reduce = cfg.reduce_motion;

    // Publish the build-time reads the drag handlers need: the current
    // order, the disabled flag, the templates and the reduce-motion branch.
    {
        let mut shared = state.lock();
        shared.ids_mirror.clone_from(&state.ids);
        shared.disabled = state.disabled;
        shared.reduce = reduce;
        shared.moved_tpl.clone_from(&cfg.moved);
        shared.restored_tpl.clone_from(&cfg.restored);
        // Lanes for rows that left the list go with them.
        shared
            .follow_lives
            .retain(|id, _| state.ids.iter().any(|live| live == id));
        shared
            .scale_lives
            .retain(|id, _| state.ids.iter().any(|live| live == id));
        shared
            .heights
            .retain(|id, _| state.ids.iter().any(|live| live == id));
    }

    // beUI's sr-only instructions paragraph, pinned zero-size so the text
    // stays in the accessibility tree (the describedby reference has no
    // Rune knob).
    let instructions = el()
        .key(format!("{key}.instructions"))
        .size(0.0, 0.0)
        .opacity(0.0)
        .child(text(cfg.instructions.clone()).key(format!("{key}.instructions.text")));

    // beUI's SortableListGroup: the ordered rows, one gap-8 column, keyed by
    // id so a reorder is a keyed move the staying rows glide through.
    let mut group = col()
        .key(format!("{key}.group"))
        .w_full()
        .gap(cfg.gap)
        .role("group")
        .label(cfg.label.clone());
    for (index, id) in state.ids.iter().enumerate() {
        group = group.child(sortable_row(state, &cfg, id, index, &on_msg, &content, t));
    }

    // beUI's SortableListUndo, `mt-4` under the group.
    let mut root = col()
        .key(key.clone())
        .w(cfg.width)
        .child(instructions)
        .child(group);
    if cfg.show_undo {
        let on_undo = Rc::clone(&on_msg);
        root = root.child(
            col()
                .key(format!("{key}.undo-row"))
                .pt(UNDO_MT)
                .child(sortable_undo(
                    state,
                    &cfg,
                    move |s: &mut S, msg| on_undo(s, msg),
                    t,
                )),
        );
    }

    // beUI's sr-only live region: the announcement reads politely.
    let live = el()
        .key(format!("{key}.live"))
        .size(0.0, 0.0)
        .opacity(0.0)
        .live_region(LiveRegion::Polite)
        .child(text(state.announcement.clone()).key(format!("{key}.live.text")));
    root.child(live)
}

/// beUI's `SortableListUndo`: the small muted pill under the group, enabled
/// while the last order differs from the current one. Its press routes
/// [`SortableMsg::Undo`] and refocuses the first moved handle (beUI's
/// `pendingFocus`).
pub fn sortable_undo<S: 'static>(
    state: &SortableState,
    cfg: &SortableList,
    on_msg: impl Fn(&mut S, SortableMsg) + 'static,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let enabled = !state.disabled && state.can_undo();
    let cell = state.shared.clone();
    let key_prefix = key.clone();

    let mut pill = row()
        .key(format!("{key}.undo"))
        .role("button")
        .label(cfg.undo.clone())
        .focusable(enabled)
        .gap(UNDO_GAP)
        .px(UNDO_PX)
        .py(UNDO_PY)
        .radius(12.0)
        .hover_fill(t.hover)
        .cursor(Cursor::Grab)
        .opacity(if enabled { 1.0 } else { 0.4 })
        .child(undo_glyph(t))
        .child(
            text(cfg.undo.clone())
                .key(format!("{key}.undo.text"))
                .font(UNDO_FONT)
                .color(t.text_secondary),
        );
    if enabled {
        pill = pill.on_press(move |s: &mut S, tx: &mut Tx| {
            on_msg(s, SortableMsg::Undo);
            let pending = cell
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pending_focus
                .take();
            if let Some(id) = pending {
                tx.focus(format!("{key_prefix}.handle.{id}"), true);
            }
        });
    }
    pill
}

/// One row (beUI's `SortableListItem` + `SortableListHandle` +
/// `SortableListItemContent` composed): the keyed shell with the layout
/// spring, the follow and lift lanes, the drag shadow, the 36 pt grip
/// handle driving the drag and the keyboard, and the caller's content.
fn sortable_row<S: 'static>(
    state: &SortableState,
    cfg: &SortableList,
    id: &str,
    index: usize,
    on_msg: &OnMsg<S>,
    content: &RowContent,
    t: &BeuiTheme,
) -> El {
    let key = cfg.key.clone();
    let id_string = id.to_string();
    let item_key = format!("{key}.item.{id}");
    let handle_key = format!("{key}.handle.{id}");
    let disabled = state.disabled;
    let reduce = cfg.reduce_motion;
    let dragging = state.drag_id.as_deref() == Some(id);
    let label = state.label_of(id).unwrap_or_else(|| id_string.clone());

    let follow_live = state.follow_live(id);
    let scale_live = state.scale_live(id);

    // The heights lane: the row's measured height feeds the shared cell the
    // shuffle's slot geometry reads (the marquee's feedback idiom), live-only
    // so measuring never rebuilds the view.
    let height_cell = state.shared.clone();
    let height_id = id_string.clone();

    // beUI's Reorder.Item shell: `relative flex items-center gap-3
    // rounded-2xl border border-border bg-background p-3`, `layout="position"`
    // on SPRING_LAYOUT — the dragged row drops its layout spring while it
    // drags (its slot changes under the follow offset), and reduce motion
    // lands every glide at once (beUI's `{ duration: 0 }`).
    let mut shell = row()
        .key(item_key)
        .w_full()
        .gap(ROW_GAP)
        .items_center()
        .padding(ROW_PADDING)
        .radius(ROW_RADIUS)
        .border(1.0, t.card_border)
        .fill(t.bg)
        .motion(if dragging || reduce {
            Spring::NONE
        } else {
            SPRING_LAYOUT
        })
        .live_offset(follow_live.smooth(FOLLOW))
        .live_scale(&scale_live)
        .on_layout_any(move |rect, tx: &mut Tx| {
            height_cell
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .heights
                .insert(height_id.clone(), rect[3]);
            tx.live_only();
        });
    if dragging {
        // beUI's `dragging && "shadow-lg"`.
        shell = shell.box_shadow(Shadow {
            spread: SHADOW_SPREAD,
            color: Color::srgba(0x00000030u32),
            ..Shadow::default()
        });
    }

    // The 36 pt grip handle (beUI's SortableListHandle): `size-9
    // rounded-full` with the two-column grip dots, grab cursor, `bg-muted`
    // hover and the 40 % disabled wash. It drives the drag and the keyboard.
    let mut handle = row()
        .key(handle_key.clone())
        .role("button")
        .label(cfg.reorder.replace("{item}", &label))
        .focusable(!disabled)
        .size(HANDLE, HANDLE)
        .radius(HANDLE / 2.0)
        .center()
        .hover_fill(t.hover)
        .cursor(Cursor::Grab)
        .child(grip(t));
    if disabled {
        handle = handle.opacity(0.4);
    } else {
        // The drag: beUI's `dragListener={false}` + `controls.start(event)` —
        // only the handle starts a drag, and the row follows the pointer
        // through its follow live. The swap test is beUI's Reorder read: the
        // dragged row's centre passing the neighbour slot's centre.
        let cell = state.shared.clone();
        let drag_id = id_string.clone();
        let follow = follow_live.clone();
        let on_swap = Rc::clone(on_msg);
        let on_finish = Rc::clone(on_msg);
        let on_arm = Rc::clone(on_msg);
        handle = handle.on_drag(move |s: &mut S, drag: &mut Drag, tx: &mut Tx| {
            match drag.phase {
                Phase::Down => {
                    let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
                    if shared.disabled {
                        return;
                    }
                    // beUI's beginDrag: snapshot the order, arm the session,
                    // lift the row.
                    let Some(start) = shared.ids_mirror.iter().position(|x| x == &drag_id) else {
                        return;
                    };
                    shared.drag = Some(DragRun {
                        id: drag_id.clone(),
                        cur_index: start,
                        dy: 0.0,
                        base: 0.0,
                        before: shared.ids_mirror.clone(),
                    });
                    if let Some(live) = shared.scale_lives.get(&drag_id) {
                        live.set(if shared.reduce { 1.0 } else { WHILE_DRAG });
                    }
                    if let Some(live) = shared.follow_lives.get(&drag_id) {
                        live.set([0.0, 0.0]);
                    }
                    drop(shared);
                    on_arm(
                        s,
                        SortableMsg::DragStart {
                            id: drag_id.clone(),
                        },
                    );
                }
                Phase::Move => {
                    let mut order: Option<Vec<String>> = None;
                    let follow_y;
                    {
                        let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
                        if !shared.drag.as_ref().is_some_and(|run| run.id == drag_id) {
                            return;
                        }
                        // Pull the session out so the swap math can read the
                        // mirror while it mutates the run.
                        let mut run = shared.drag.take().unwrap();
                        // The row may have left the list mid-drag.
                        if !shared.ids_mirror.iter().any(|x| x == &drag_id) {
                            return;
                        }
                        run.dy = drag.dy;
                        let count = shared.ids_mirror.len();
                        run.cur_index = run.cur_index.min(count.saturating_sub(1));
                        // beUI's Reorder shuffle: swap with the neighbour the
                        // moment the dragged row's centre passes the
                        // neighbour slot's centre, re-basing the follow
                        // offset by the slot-top delta each time so the row
                        // stays under the pointer.
                        let mut swapped = false;
                        loop {
                            let (_, centers) = geometry(&shared);
                            let count = shared.ids_mirror.len();
                            let cur = run.cur_index;
                            let visual = centers[cur] + run.dy - run.base;
                            if cur + 1 < count && visual > centers[cur + 1] {
                                shared.ids_mirror.swap(cur, cur + 1);
                                let tops = geometry(&shared).0;
                                run.base += tops[cur + 1] - tops[cur];
                                run.cur_index = cur + 1;
                                swapped = true;
                            } else if cur > 0 && visual < centers[cur - 1] {
                                shared.ids_mirror.swap(cur, cur - 1);
                                let tops = geometry(&shared).0;
                                run.base += tops[cur - 1] - tops[cur];
                                run.cur_index = cur - 1;
                                swapped = true;
                            } else {
                                break;
                            }
                        }
                        follow_y = run.dy - run.base;
                        if swapped {
                            order = Some(shared.ids_mirror.clone());
                        }
                        shared.drag = Some(run);
                    }
                    follow.set([0.0, follow_y]);
                    if let Some(next) = order {
                        // The swap rebuilds (the staying rows glide); the
                        // caller mirrors the order into the state.
                        on_swap(s, SortableMsg::Order(next));
                    } else {
                        tx.live_only();
                    }
                }
                Phase::Up => {
                    let msg = {
                        let mut shared = cell.lock().unwrap_or_else(PoisonError::into_inner);
                        if !shared.drag.as_ref().is_some_and(|run| run.id == drag_id) {
                            return;
                        }
                        let run = shared.drag.take().unwrap();
                        if let Some(live) = shared.scale_lives.get(&drag_id) {
                            live.set(1.0);
                        }
                        // The row returns to its slot on release (beUI's
                        // layout spring taking the drag transform back): the
                        // follow lane glides home whether or not the order
                        // changed.
                        if let Some(live) = shared.follow_lives.get(&drag_id) {
                            live.set([0.0, 0.0]);
                        }
                        // beUI's finishDrag: only a changed order books the
                        // undo snapshot and the announcement.
                        (run.before.len() == shared.ids_mirror.len()
                            && run
                                .before
                                .iter()
                                .zip(shared.ids_mirror.iter())
                                .any(|(a, b)| a != b))
                        .then(|| SortableMsg::DragEnd {
                            id: drag_id.clone(),
                            before: run.before,
                        })
                    };
                    if let Some(msg) = msg {
                        on_finish(s, msg);
                    } else {
                        tx.live_only();
                    }
                }
            }
        });

        // The keyboard map (beUI's handle onKeyDown): ArrowUp/ArrowDown move
        // one slot, Home and End jump to the edges, modifier chords fall
        // through. beUI also ignores Alt/Ctrl/Meta here.
        let cell = state.shared.clone();
        let key_id = id_string.clone();
        let on_key_msg = Rc::clone(on_msg);
        handle = handle.on_key(move |s: &mut S, ev: &rune::KeyEvent, _tx: &mut Tx| {
            let unavailable = cell.lock().unwrap_or_else(PoisonError::into_inner).disabled;
            if unavailable || ev.mods != Mods::NONE {
                return false;
            }
            let dir = match ev.key {
                Key::Up => MoveDirection::Up,
                Key::Down => MoveDirection::Down,
                Key::Home => MoveDirection::First,
                Key::End => MoveDirection::Last,
                _ => return false,
            };
            on_key_msg(
                s,
                SortableMsg::KeyMove {
                    id: key_id.clone(),
                    dir,
                },
            );
            true
        });
    }

    // beUI's SortableListItemContent (`min-w-0 flex-1`) around the caller's
    // row body.
    let body = content(index, &id_string);
    shell.child(handle).child(
        row()
            .key(format!("{key}.content.{id}"))
            .grow(1.0)
            .shrink_by(0.0)
            .min_w(0.0)
            .child(body),
    )
}

/// The handle's grip dots — lucide `GripVertical`'s two columns of three.
fn grip(t: &BeuiTheme) -> El {
    let dot = |n: &str| {
        el().key(format!("grip.{n}"))
            .size(GRIP_DOT, GRIP_DOT)
            .radius(GRIP_DOT / 2.0)
            .fill(t.text_secondary)
    };
    let column = |side: &str| {
        col()
            .key(format!("grip.{side}"))
            .gap(3.0)
            .child(dot(&format!("{side}.1")))
            .child(dot(&format!("{side}.2")))
            .child(dot(&format!("{side}.3")))
    };
    row()
        .key("grip")
        .gap(2.6)
        .child(column("l"))
        .child(column("r"))
}

/// The undo pill's glyph — lucide `Undo2` at 13 pt, simplified to four bars:
/// the left chevron head, the top run, the right drop and the bottom run
/// (the arc becomes a square hook at this size).
fn undo_glyph(t: &BeuiTheme) -> El {
    let bar = |n: &str, x: f32, y: f32, len: f32, rot: f32| {
        el().key(format!("undo.{n}"))
            .absolute(x - len / 2.0, y - STROKE / 2.0)
            .size(len, STROKE)
            .radius(STROKE / 2.0)
            .rotate(rot)
            .fill(t.text_secondary)
    };
    // lucide's 24 box scaled to 13: the vertex sits at (2.2, 4.9), the arms
    // run 3.8 pt at ±45°, the top run 5.7 pt, the hook drops 5.6 pt.
    el().key("undo-glyph")
        .size(UNDO_ICON, UNDO_ICON)
        .child(bar("head-up", 3.5, 3.5, 3.8, -std::f32::consts::FRAC_PI_4))
        .child(bar("head-down", 3.5, 6.2, 3.8, std::f32::consts::FRAC_PI_4))
        .child(bar("top", 5.0, 4.9, 5.7, 0.0))
        .child(bar("drop", 7.9, 7.7, 5.6, std::f32::consts::FRAC_PI_2))
        .child(bar("bottom", 6.9, 10.5, 2.0, 0.0))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, KeyEvent, Mods, Runtime};

    use super::*;
    use crate::theme::theme;

    /// beUI's preview tasks, verbatim.
    const TASKS: [(&str, &str, &str); 4] = [
        ("research", "Collect references", "Find the right direction"),
        (
            "design",
            "Explore the visual system",
            "Type, color, and composition",
        ),
        (
            "build",
            "Build the first prototype",
            "Make the interaction tangible",
        ),
        (
            "ship",
            "Ship something useful",
            "Polish the details and release",
        ),
    ];

    const TITLE_FONT: TextStyle = TextStyle {
        size: 14.0,
        weight: 500.0,
        line_height: 20.0,
        tracking: 0.0,
        ..type_::BODY
    };
    const DETAIL_FONT: TextStyle = TextStyle {
        size: 12.0,
        weight: 400.0,
        line_height: 16.0,
        tracking: 0.0,
        ..type_::BODY
    };
    const IDX_FONT: TextStyle = TextStyle {
        size: 11.0,
        weight: 400.0,
        line_height: 16.0,
        tracking: 0.0,
        ..type_::BODY
    };

    #[derive(Default)]
    struct S {
        list: Option<SortableState>,
        log: Vec<String>,
    }

    /// The caller's wiring, beUI's composition verbatim: every message lands
    /// back in the state (and would re-order the caller's own items).
    fn route(s: &mut S, msg: SortableMsg) {
        match msg {
            SortableMsg::Order(next) => {
                s.list.as_mut().unwrap().set_order(next);
                s.log.push("order".to_string());
            }
            SortableMsg::DragStart { id } => {
                s.list.as_mut().unwrap().begin_drag(&id);
                s.log.push(format!("drag-start {id}"));
            }
            SortableMsg::DragEnd { id, before } => {
                s.list.as_mut().unwrap().end_drag(&id, before);
                s.log.push(format!("drag-end {id}"));
            }
            SortableMsg::KeyMove { id, dir } => {
                s.list.as_mut().unwrap().move_item(&id, dir);
                s.log.push(format!("key {id}"));
            }
            SortableMsg::Undo => {
                s.list.as_mut().unwrap().undo();
                s.log.push("undo".to_string());
            }
        }
    }

    fn demo_row(index: usize, id: &str, t: &BeuiTheme) -> El {
        let (_, title, detail) = TASKS
            .iter()
            .find(|(key, _, _)| *key == id)
            .copied()
            .unwrap_or((id, id, ""));
        row()
            .key(format!("demo.{id}"))
            .gap(ROW_GAP)
            .items_center()
            .child(
                el().key(format!("demo.disc.{id}"))
                    .size(40.0, 40.0)
                    .radius(20.0)
                    .fill(t.hover),
            )
            .child(
                col()
                    .key(format!("demo.copy.{id}"))
                    .gap(2.0)
                    .grow(1.0)
                    .shrink_by(0.0)
                    .min_w(0.0)
                    .child(
                        text(title)
                            .key(format!("demo.title.{id}"))
                            .font(TITLE_FONT)
                            .color(t.text),
                    )
                    .child(
                        text(detail)
                            .key(format!("demo.detail.{id}"))
                            .font(DETAIL_FONT)
                            .color(t.text_secondary),
                    ),
            )
            .child(
                text(format!("{:02}", index + 1))
                    .key(format!("demo.idx.{id}"))
                    .font(IDX_FONT)
                    .color(t.text_secondary),
            )
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let state = s.list.as_ref().unwrap();
        sortable_list(
            state,
            SortableList::new(),
            route,
            move |index, id| demo_row(index, id, &t),
            &t,
        )
    }

    fn seeded() -> S {
        let mut s = S::default();
        let state = SortableState::new(TASKS.iter().map(|(id, _, _)| id.to_string()).collect());
        state.set_labels(
            TASKS
                .iter()
                .map(|(id, title, _)| (id.to_string(), title.to_string())),
        );
        s.list = Some(state);
        s
    }

    fn seeded_disabled() -> S {
        let mut s = S::default();
        let state = SortableState::new(TASKS.iter().map(|(id, _, _)| id.to_string()).collect())
            .disabled(true);
        state.set_labels(
            TASKS
                .iter()
                .map(|(id, title, _)| (id.to_string(), title.to_string())),
        );
        s.list = Some(state);
        s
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

    fn order(s: &S) -> Vec<&str> {
        s.list
            .as_ref()
            .unwrap()
            .ids()
            .iter()
            .map(|id| id.as_str())
            .collect()
    }

    fn key(rt: &mut Runtime<S>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
    }

    fn focus_handle(rt: &mut Runtime<S>, id: &str) {
        let label = format!(
            "Reorder {}",
            TASKS.iter().find(|(key, _, _)| *key == id).unwrap().1
        );
        rt.try_focus_by_role("button", &label)
            .expect("the handle focuses by its label");
    }

    #[test]
    fn rows_render_in_order_with_labelled_handles() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);

        let mut tops = Vec::new();
        for (index, (id, _, _)) in TASKS.iter().enumerate() {
            let item = rect(&rt, &format!("sortable.item.{id}"));
            assert_eq!(item[2], 520.0, "row {index} fills the 520 pt window");
            tops.push(item[1]);
            let handle = rect(&rt, &format!("sortable.handle.{id}"));
            assert_eq!(handle[2], HANDLE, "the {id} handle is 36 pt wide");
            assert_eq!(handle[3], HANDLE, "the {id} handle is 36 pt tall");
        }
        assert!(
            tops.windows(2).all(|pair| pair[1] > pair[0]),
            "rows stack top to bottom in ids order"
        );

        // beUI's handle labels: "Reorder {item}".
        focus_handle(&mut rt, "build");
        assert_eq!(
            rt.presented_focus_key(),
            Some("sortable.handle.build"),
            "the build handle focuses by its label"
        );
    }

    #[test]
    fn arrow_down_moves_the_row_and_announces_it() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);
        focus_handle(&mut rt, "research");

        key(&mut rt, Key::Down);
        settle(&mut rt);

        let state = rt.state.list.as_ref().unwrap();
        assert_eq!(order(&rt.state), ["design", "research", "build", "ship"]);
        assert_eq!(
            state.announcement(),
            "Collect references moved to position 2 of 4.",
            "beUI's moved announcement, verbatim"
        );
        assert!(state.can_undo(), "the move books the undo snapshot");

        // The row's slot changed under it — the keyed move.
        let research = rect(&rt, "sortable.item.research");
        let design = rect(&rt, "sortable.item.design");
        assert!(research[1] > design[1], "research now sits below design");
        assert!(rt.state.log.iter().any(|entry| entry == "key research"));
    }

    #[test]
    fn home_and_end_jump_to_the_edges() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);
        focus_handle(&mut rt, "build");

        key(&mut rt, Key::End);
        settle(&mut rt);
        assert_eq!(order(&rt.state), ["research", "design", "ship", "build"]);

        key(&mut rt, Key::Home);
        settle(&mut rt);
        assert_eq!(order(&rt.state), ["build", "research", "design", "ship"]);
    }

    #[test]
    fn undo_restores_the_order_and_refocuses_the_first_moved_handle() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);
        focus_handle(&mut rt, "research");
        key(&mut rt, Key::Down);
        settle(&mut rt);
        assert!(rt.state.list.as_ref().unwrap().can_undo());

        // The undo pill: press it, the order restores and beUI's
        // pendingFocus lands on the first moved handle.
        let (x, y) = rt.find("sortable.undo").expect("the undo pill is mounted");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);

        assert_eq!(order(&rt.state), ["research", "design", "build", "ship"]);
        assert_eq!(
            rt.state.list.as_ref().unwrap().announcement(),
            "Previous order restored.",
            "beUI's restored announcement, verbatim"
        );
        assert_eq!(
            rt.presented_focus_key(),
            Some("sortable.handle.research"),
            "focus lands on the first moved handle"
        );
        assert!(!rt.state.list.as_ref().unwrap().can_undo(), "one undo step");
    }

    #[test]
    fn dragging_the_handle_reorders_and_books_the_undo_snapshot() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);
        let (x, y) = rt.find("sortable.handle.research").unwrap();

        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.list.as_ref().unwrap().dragging(),
            Some("research"),
            "the handle arms the drag"
        );

        // One full pitch past the neighbour's centre swaps them (beUI's
        // Reorder read). The row pitch is the 64 pt estimate + the gap.
        for i in 1..=11 {
            rt.pointer_move(x, y + i as f32 * 8.0);
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(
            order(&rt.state),
            ["design", "research", "build", "ship"],
            "the swap fired mid-drag and the caller mirrored it"
        );

        rt.pointer_up(x, y + 88.0);
        settle(&mut rt);
        assert_eq!(order(&rt.state), ["design", "research", "build", "ship"]);
        let state = rt.state.list.as_ref().unwrap();
        assert_eq!(state.dragging(), None, "the drag closed");
        assert!(state.can_undo(), "the drag books the undo snapshot");
        assert_eq!(
            state.announcement(),
            "Collect references moved to position 2 of 4.",
            "the finish announcement reads the new slot"
        );
        assert!(rt.state.log.iter().any(|entry| entry == "order"));
        assert!(
            rt.state
                .log
                .iter()
                .any(|entry| entry == "drag-end research")
        );
    }

    #[test]
    fn the_dragged_row_follows_the_pointer_and_the_others_glide() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);
        let (x, y) = rt.find("sortable.handle.research").unwrap();
        let home = rect(&rt, "sortable.item.research")[1];

        rt.pointer_down(x, y);
        for i in 1..=5 {
            rt.pointer_move(x, y + i as f32 * 8.0);
            rt.frame(1.0 / 60.0);
        }
        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
        }

        // 40 pt of travel, still under the swap threshold: the row rides its
        // follow offset (beUI's 1:1 Reorder tracking, smoothed by a frame or
        // two), and no swap fired yet.
        assert_eq!(order(&rt.state), ["research", "design", "build", "ship"]);
        let travel = rect(&rt, "sortable.item.research")[1] - home;
        assert!(
            (travel - 40.0).abs() < 8.0,
            "the row follows the pointer (travel {travel})"
        );

        rt.pointer_up(x, y + 40.0);
        settle(&mut rt);
        let back = rect(&rt, "sortable.item.research")[1] - home;
        assert!(back.abs() < 1.0, "the release glides home ({back})");
    }

    #[test]
    fn a_release_under_the_threshold_snaps_back_without_reordering() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);
        let (x, y) = rt.find("sortable.handle.research").unwrap();

        rt.pointer_down(x, y);
        for i in 1..=2 {
            rt.pointer_move(x, y + i as f32 * 6.0);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x, y + 12.0);
        settle(&mut rt);

        assert_eq!(order(&rt.state), ["research", "design", "build", "ship"]);
        assert!(!rt.state.log.iter().any(|entry| entry == "order"));
        assert!(!rt.state.list.as_ref().unwrap().can_undo());
    }

    #[test]
    fn disabled_freezes_the_drag_the_keys_and_the_undo() {
        let s = seeded_disabled();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);

        // The handle is unfocusable (beUI's disabled button) — the keyboard
        // path never arms.
        let label = "Reorder Collect references";
        assert!(
            rt.try_focus_by_role("button", label).is_err(),
            "the disabled handle refuses focus"
        );

        // The drag is guarded in the handler: nothing arms, nothing swaps.
        let (x, y) = rt.find("sortable.handle.research").unwrap();
        rt.pointer_down(x, y);
        for i in 1..=11 {
            rt.pointer_move(x, y + i as f32 * 8.0);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x, y + 88.0);
        settle(&mut rt);
        assert_eq!(rt.state.list.as_ref().unwrap().dragging(), None);
        assert_eq!(order(&rt.state), ["research", "design", "build", "ship"]);
        assert!(!rt.state.log.iter().any(|entry| entry == "order"));
        assert!(!rt.state.list.as_ref().unwrap().can_undo());
    }

    #[test]
    fn the_live_region_carries_the_instructions_and_the_announcements() {
        let s = seeded();
        let mut rt = Runtime::new(s, view, (520.0, 420.0), env());
        rt.frame(0.0);

        // beUI's sr-only instructions paragraph, pinned zero-size.
        let instructions = rect(&rt, "sortable.instructions");
        assert_eq!(instructions[2], 0.0, "the instructions pin is zero-width");
        assert_eq!(instructions[3], 0.0, "the instructions pin is zero-height");

        focus_handle(&mut rt, "ship");
        key(&mut rt, Key::Up);
        settle(&mut rt);
        assert_eq!(
            rt.state.list.as_ref().unwrap().announcement(),
            "Ship something useful moved to position 3 of 4.",
        );
    }
}
