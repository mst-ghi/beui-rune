//! The beUI `Table`, ported from React + Motion to a Rune element builder.
//!
//! beUI's table is a virtualized data grid that stays smooth at ten thousand
//! rows by rendering only the rows in view, with sortable headers, checkbox
//! row selection that survives sorts, a sticky header, skeleton loading rows
//! and an end-reached callback for infinite loading.
//!
//! Rune already owns the hardest part: [`El::virtual_rows`] mounts only the
//! rows in view on its own (beUI reached for `@tanstack/react-virtual`), and
//! the header lives outside the scroll viewport, so it is sticky by
//! construction. The header and body rows share one [`GridTrack`] list —
//! [`GridTrack::fixed`] where beUI's columns declare a width, `fr(1.0)` where
//! they share the remainder — so columns line up across the two. Sorting is
//! the controlled pattern: a header press cycles asc → desc → none and
//! reports the next [`SortState`]; the caller owns the ordering and hands the
//! rows back in display order. Selection is the same: rows report their ids,
//! the caller owns the set. Sorted headers announce themselves with
//! [`El::sorted`] on their `columnheader` role, rows and cells carry
//! `row`/`gridcell` roles with 1-based column indexes, and the whole grid
//! announces `row_count`/`column_count` — beUI's `aria-sort` and table
//! semantics verbatim.
//!
//! Scoped out of this pass and deferred: column resize and reorder drags,
//! inline cell editing, the hover row/column menus (window-level overlay
//! handles — Tier 3 territory), and `overscan` tuning (Rune's virtual rows
//! choose their own window). What the port keeps from beUI's loading states:
//! skeleton rows that pulse on an opacity loop (beUI's `animate-pulse`) and
//! the end-reached callback, which fires while the viewport sits within four
//! rows of the bottom and pauses while [`Table::loading`] is set.

use std::borrow::Cow;
use std::rc::Rc;

use rune::tok::type_;
use rune::{
    Color, Curve, Easing, El, GridTrack, GrowthSpec, LoopSpec, ScrollSpec, TextStyle, col, el, row,
    text,
};

use crate::theme::BeuiTheme;
use crate::{Checkbox, checkbox};

/// The selection column's width (beUI's `CHECKBOX_PX`).
const CHECKBOX_PX: f32 = 48.0;
/// Cell inline padding (beUI's `px-4`).
const CELL_PX: f32 = 16.0;
/// Header and cell type.
const CELL_TEXT: TextStyle = TextStyle {
    size: 14.0,
    line_height: 20.0,
    ..type_::BODY
};
const HEADER_TEXT: TextStyle = TextStyle {
    size: 13.0,
    weight: 500.0,
    line_height: 18.0,
    ..type_::BODY
};
/// The sort chevron flip (`0.18s ease-out` in beUI's header).
const CHEV_FLIP: Curve = Curve::Tween {
    duration: 0.18,
    easing: Easing::EASE_OUT,
};
/// How close to the bottom the end-reached callback fires (beUI's
/// `rowHeight * 4` dwell zone).
const END_ZONE_ROWS: f32 = 4.0;

/// Text alignment inside a column (beUI's `align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAlign {
    /// Content hugs the cell's leading edge (the default).
    #[default]
    Left,
    /// Content centres in the cell.
    Center,
    /// Content hugs the cell's trailing edge.
    Right,
}

/// Cell text alignment as the row's main-axis justification (beUI's
/// `alignText` / `alignFlex`).
fn justify(align: CellAlign, line: El) -> El {
    match align {
        CellAlign::Left => line.justify_start(),
        CellAlign::Center => line.justify_center(),
        CellAlign::Right => line.justify_end(),
    }
}

/// One column of the table.
#[derive(Clone, Debug)]
pub struct TableColumn {
    /// Stable key; the sort reports it and headers announce it.
    pub key: String,
    /// Header text.
    pub header: String,
    /// Whether pressing the header cycles the sort by this column.
    pub sortable: bool,
    /// Text alignment inside the column's cells.
    pub align: CellAlign,
    /// Fixed column width in points, or `None` to share the remaining width
    /// equally (beUI's `width` in px vs the `fr` remainder).
    pub width: Option<f32>,
}

impl TableColumn {
    /// A left-aligned, unsorted column sharing the remainder.
    pub fn new(key: impl Into<String>, header: impl Into<String>) -> TableColumn {
        TableColumn {
            key: key.into(),
            header: header.into(),
            sortable: false,
            align: CellAlign::Left,
            width: None,
        }
    }

    /// Lets pressing the header sort by this column.
    pub fn sortable(mut self, sortable: bool) -> TableColumn {
        self.sortable = sortable;
        self
    }

    /// Sets the cell text alignment.
    pub fn align(mut self, align: CellAlign) -> TableColumn {
        self.align = align;
        self
    }

    /// Pins the column's width in points.
    pub fn width(mut self, width: f32) -> TableColumn {
        self.width = Some(width);
        self
    }
}

/// Sort order (beUI's `SortDirection`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    /// Smallest first.
    Asc,
    /// Largest first.
    Desc,
}

/// The active sort (beUI's `SortState`): which column and which order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortState {
    /// The sorted column's key.
    pub key: String,
    /// The sort order.
    pub direction: SortDirection,
}

impl SortState {
    /// A sort by `key`, smallest first.
    pub fn asc(key: impl Into<String>) -> Option<SortState> {
        Some(SortState {
            key: key.into(),
            direction: SortDirection::Asc,
        })
    }

    /// Cycles beUI's ascending → descending → none for a header press.
    fn next(current: Option<&SortState>, key: &str) -> Option<SortState> {
        match current {
            Some(s) if s.key == key => match s.direction {
                SortDirection::Asc => Some(SortState {
                    key: key.to_string(),
                    direction: SortDirection::Desc,
                }),
                SortDirection::Desc => None,
            },
            _ => SortState::asc(key),
        }
    }
}

/// Knobs for [`table`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct Table {
    columns: Vec<TableColumn>,
    /// Scroll viewport height in points (beUI's `height`, default 440).
    height: f32,
    /// Fixed row height in points (beUI's `rowHeight`, default 48).
    row_height: f32,
    /// Renders the leading checkbox column with select-all (beUI's
    /// `selectable`).
    selectable: bool,
    /// The current sort, as the caller keeps it (beUI's controlled `sort`).
    sort: Option<SortState>,
    /// Whether every row is selected (drives the header checkbox).
    all_selected: bool,
    /// Whether some rows but not all are selected (the header checkbox's
    /// mixed state).
    some_selected: bool,
    /// Whether a load is in flight: pauses end-reached and shows skeleton
    /// rows (beUI's `loading`).
    loading: bool,
    /// Rows shown while loading more (beUI's `skeletonRows`, default 3).
    skeleton_rows: usize,
    /// Shown in place of rows when there are none (beUI's `emptyState`).
    empty: String,
    /// Accessible name for the whole grid.
    label: String,
    /// Accessible name of the header checkbox (beUI's `selectAll`).
    select_all_label: String,
}

impl Default for Table {
    fn default() -> Self {
        Table {
            columns: Vec::new(),
            height: 440.0,
            row_height: 48.0,
            selectable: false,
            sort: None,
            all_selected: false,
            some_selected: false,
            loading: false,
            skeleton_rows: 3,
            empty: "No data".into(),
            label: "Table".into(),
            select_all_label: "Select all rows".into(),
        }
    }
}

impl Table {
    /// A table over the given columns, viewport 440 pt tall, rows 48 pt.
    pub fn new(columns: impl IntoIterator<Item = TableColumn>) -> Table {
        Table {
            columns: columns.into_iter().collect(),
            ..Table::default()
        }
    }

    /// Sets the scroll viewport height (beUI's `height`).
    pub fn height(mut self, height: f32) -> Table {
        self.height = height;
        self
    }

    /// Sets the fixed row height (beUI's `rowHeight`).
    pub fn row_height(mut self, row_height: f32) -> Table {
        self.row_height = row_height;
        self
    }

    /// Renders the leading checkbox column with select-all (beUI's
    /// `selectable`).
    pub fn selectable(mut self, selectable: bool) -> Table {
        self.selectable = selectable;
        self
    }

    /// Sets the current sort (beUI's controlled `sort`).
    pub fn sort(mut self, sort: Option<SortState>) -> Table {
        self.sort = sort;
        self
    }

    /// Sets whether every row is selected (drives the header checkbox).
    pub fn all_selected(mut self, all_selected: bool) -> Table {
        self.all_selected = all_selected;
        self
    }

    /// Sets whether some rows but not all are selected (the header
    /// checkbox's mixed dash).
    pub fn some_selected(mut self, some_selected: bool) -> Table {
        self.some_selected = some_selected;
        self
    }

    /// Sets the loading flag: pauses end-reached and shows skeleton rows.
    pub fn loading(mut self, loading: bool) -> Table {
        self.loading = loading;
        self
    }

    /// Sets how many skeleton rows show while loading more.
    pub fn skeleton_rows(mut self, skeleton_rows: usize) -> Table {
        self.skeleton_rows = skeleton_rows;
        self
    }

    /// Sets the empty-state text (beUI's `emptyState`, default "No data").
    pub fn empty(mut self, empty: impl Into<String>) -> Table {
        self.empty = empty.into();
        self
    }

    /// Sets the grid's accessible name.
    pub fn label(mut self, label: impl Into<String>) -> Table {
        self.label = label.into();
        self
    }

    /// Sets the header checkbox's accessible name (beUI's `selectAll`).
    pub fn select_all_label(mut self, label: impl Into<String>) -> Table {
        self.select_all_label = label.into();
        self
    }
}

/// Renders a beUI table. The caller owns the data and its display order —
/// `row_key` names each display row (the stable id the sort survives),
/// `row_cells` answers each column's text, and `is_selected` answers whether
/// a display row is selected. `on_sort` reports the next sort to apply after
/// a header press; `on_toggle_row` reports a row id whose checkbox flipped;
/// `on_toggle_all` reports the header checkbox's new state; `on_end_reached`
/// fires while the viewport sits in the bottom four rows and `loading` is
/// off — the caller loads the next page and grows its row list.
///
/// ```rust,ignore
/// table(
///     Table::new(cols).height(320.0).selectable(true)
///         .sort(s.table_sort.clone()).all_selected(all).some_selected(some)
///         .loading(s.loading),
///     s.rows.len(),
///     |s: &App, i| s.rows[i].id.clone(),
///     |s: &App, i| s.rows[i].cells.clone(),
///     |s: &App, i| s.selected.contains(&s.rows[i].id),
///     |s: &mut App, sort| s.apply_sort(sort),
///     |s: &mut App, id: &str| s.toggle_row(id),
///     |s: &mut App, all| s.select_all(all),
///     |s: &mut App| s.load_more(),
///     &t,
/// )
/// ```
#[allow(clippy::too_many_arguments)]
pub fn table<S: 'static>(
    cfg: Table,
    count: usize,
    row_key: impl Fn(&S, usize) -> String + 'static,
    row_cells: impl Fn(&S, usize) -> Vec<String> + 'static,
    is_selected: impl Fn(&S, usize) -> bool + 'static,
    on_sort: impl Fn(&mut S, Option<SortState>) + 'static,
    on_toggle_row: impl Fn(&mut S, &str) + 'static,
    on_toggle_all: impl Fn(&mut S, bool) + 'static,
    on_end_reached: impl Fn(&mut S) + 'static,
    t: &BeuiTheme,
) -> El {
    let Table {
        columns,
        height,
        row_height,
        selectable,
        sort,
        all_selected,
        some_selected,
        loading,
        skeleton_rows,
        empty,
        label,
        select_all_label,
    } = cfg;
    let ncols = columns.len();
    let aligns: Vec<CellAlign> = columns.iter().map(|c| c.align).collect();
    let border_color = t.card_border;
    let t_body = *t;

    // One track list shared by the header and every body row, so columns
    // line up across the two: fixed where beUI declares a width, `fr` for
    // the shared remainder, and a leading checkbox column when selectable.
    let mut tracks: Vec<GridTrack> = Vec::with_capacity(ncols + 1);
    if selectable {
        tracks.push(GridTrack::fixed(CHECKBOX_PX));
    }
    for column in &columns {
        tracks.push(match column.width {
            Some(w) => GridTrack::fixed(w),
            None => GridTrack::fr(1.0),
        });
    }
    let tracks = Rc::new(tracks);
    let tracks_header = Rc::clone(&tracks);

    // ── The header: outside the scroll viewport, sticky by construction ──
    let on_sort = Rc::new(on_sort);
    let mut header = row()
        .key("table-header")
        .role("row")
        .row_index(1)
        .grid_columns(&tracks_header)
        .h(row_height)
        .w_full()
        .fill(t.control_track);
    if selectable {
        header = header.child(
            col()
                .key("th-select")
                .role("columnheader")
                .column_index(1)
                .h(row_height)
                .center()
                .child(checkbox(
                    Checkbox::new()
                        .checked(all_selected)
                        .indeterminate(!all_selected && some_selected),
                    &select_all_label,
                    move |s: &mut S, all: bool| on_toggle_all(s, all),
                    t,
                )),
        );
    }
    for (i, column) in columns.iter().enumerate() {
        let col_index = i + 1 + selectable as usize;
        let active = sort.as_ref().is_some_and(|s| s.key == column.key);
        let desc = active
            && sort
                .as_ref()
                .is_some_and(|s| s.direction == SortDirection::Desc);
        let key = column.key.clone();
        let on_sort = Rc::clone(&on_sort);
        let current = sort.clone();
        let mut cell = row()
            .key(format!("th-{}", column.key))
            .role("columnheader")
            .label(column.header.clone())
            .column_index(col_index)
            .sorted(active.then_some(!desc))
            .h(row_height)
            .center_y()
            .px(CELL_PX)
            .gap(4.0)
            .child(
                text(column.header.clone())
                    .key(format!("th-label-{}", column.key))
                    .font(HEADER_TEXT)
                    .color(if active { t.text } else { t.text_secondary }),
            );
        if column.sortable {
            cell = cell.child(
                el().key(format!("th-chev-{}", column.key))
                    .a11y_hidden()
                    .size(14.0, 14.0)
                    .center()
                    // beUI's sort chevron: drawn up, flips 180° for
                    // descending, faint while the column isn't the sort key.
                    .opacity(if active { 1.0 } else { 0.35 })
                    .rotate(if desc { std::f32::consts::PI } else { 0.0 })
                    .rotate_motion(CHEV_FLIP)
                    .child(crate::collapsible::chevron_down(
                        format!("th-chev-bar-{}", column.key),
                        t.text,
                    )),
            );
            cell =
                cell.on_press(move |s: &mut S| on_sort(s, SortState::next(current.as_ref(), &key)));
        }
        header = header.child(cell);
    }

    // ── The body: virtual rows in a scroll viewport ──
    let row_key = Rc::new(row_key);
    let row_key_for_keys = Rc::clone(&row_key);
    let row_cells = Rc::new(row_cells);
    let is_selected = Rc::new(is_selected);
    let tracks_body = Rc::clone(&tracks);
    let on_toggle_row = Rc::new(on_toggle_row);
    let row_height_body = row_height;
    let selectable_body = selectable;
    let aligns_body = Rc::new(aligns);
    let aligns_for_skeletons = Rc::clone(&aligns_body);
    let build = move |s: &S, i: usize| {
        let tracks = Rc::clone(&tracks_body);
        let aligns = Rc::clone(&aligns_body);
        let on_toggle_row = Rc::clone(&on_toggle_row);
        let id = row_key(s, i);
        let cells = row_cells(s, i);
        let selected = is_selected(s, i);
        let version = (selected, cells.clone());
        let id_for_handler = id.clone();
        rune::memo(format!("row-{id}"), version, move || {
            let t = t_body;
            let id = id_for_handler.clone();
            let mut line = row()
                .key(format!("row-{id}"))
                .role("row")
                .grid_columns(&tracks)
                .h(row_height_body)
                .w_full()
                .fill(if selected {
                    t.control_track
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(t.hover)
                .border_sides([0.0, 0.0, 1.0, 0.0], border_color);
            if selectable_body {
                let id_cell = id.clone();
                let on_toggle_row = Rc::clone(&on_toggle_row);
                line = line.child(
                    col()
                        .key(format!("row-sel-{id}"))
                        .role("gridcell")
                        .column_index(1)
                        .h(row_height_body)
                        .center()
                        .child(checkbox(
                            Checkbox::new().checked(selected),
                            &format!("Select row {id}"),
                            move |s: &mut S, _| on_toggle_row(s, &id_cell),
                            &t,
                        )),
                );
            }
            for (c, cell_text) in cells.iter().enumerate() {
                let col_no = c + 1 + selectable_body as usize;
                let align = aligns.get(c).copied().unwrap_or_default();
                line = line.child(
                    row()
                        .key(format!("cell-{id}-{c}"))
                        .role("gridcell")
                        .column_index(col_no)
                        .h(row_height_body)
                        .center_y()
                        .px(CELL_PX)
                        .child(justify(
                            align,
                            text(cell_text.clone())
                                .font(CELL_TEXT)
                                .color(t.text)
                                .truncate(),
                        )),
                );
            }
            line
        })
    };

    let rows_view = col()
        .key("table-rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            row_height,
            {
                let row_key = Rc::clone(&row_key_for_keys);
                move |s: &S, i| Cow::Owned(row_key(s, i))
            },
            build,
        );

    let mut scroll_body = col().key("table-body").w_full().child(rows_view);

    // beUI's loading states: skeleton rows while a load is in flight (and
    // as the whole body when there is nothing else yet), otherwise the
    // empty state. They ride beside the virtual container — virtual_rows
    // builds its own rows and takes no children.
    if loading {
        let mut skels = col().key("table-skeletons").w_full();
        let n = if count == 0 {
            ((height / row_height) as usize).max(1)
        } else {
            skeleton_rows
        };
        for r in 0..n {
            let mut skel = row()
                .key(format!("skeleton-{r}"))
                .grid_columns(&tracks)
                .h(row_height)
                .w_full()
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], border_color);
            if selectable {
                skel = skel.child(col().key(format!("skeleton-sel-{r}")).h(row_height));
            }
            for (c, align) in aligns_for_skeletons.iter().enumerate() {
                skel = skel.child(
                    row()
                        .key(format!("skeleton-{r}-{c}"))
                        .h(row_height)
                        .center_y()
                        .px(CELL_PX)
                        .child(justify(
                            *align,
                            el().key(format!("skeleton-bar-{r}-{c}"))
                                .h(12.0)
                                .w_frac(0.66)
                                .radius(6.0)
                                .fill(t.text.alpha(0.08))
                                .looping(LoopSpec::opacity(1.5, 0.0, 0.45, 1.0)),
                        )),
                );
            }
            skels = skels.child(skel);
        }
        scroll_body = scroll_body.child(skels);
    } else if count == 0 {
        scroll_body = scroll_body.child(
            col()
                .key("table-empty")
                .w_full()
                .padding(40.0)
                .center()
                .child(text(empty).font(CELL_TEXT).color(t.text_secondary)),
        );
    }

    let on_end_reached = Rc::new(on_end_reached);
    let end_zone = row_height * END_ZONE_ROWS;
    let viewport = col()
        .key("table-scroll")
        .w_full()
        .h(height)
        .scroll(ScrollSpec::default())
        .on_scroll_offset_state(move |s: &mut S, pos, _tx| {
            if !loading && count > 0 && pos.max[1] - pos.offset[1] < end_zone {
                on_end_reached(s);
            }
        })
        .child(scroll_body);

    col()
        .key("table")
        .role("table")
        .label(label)
        .row_count(count)
        .column_count(ncols + selectable as usize)
        .w_full()
        .fill(t.bg)
        .border(1.0, t.card_border)
        .child(header)
        .child(viewport)
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime};

    use super::*;
    use crate::theme::theme;

    /// Three columns, six deterministic rows, two sortable.
    fn cols() -> Vec<TableColumn> {
        vec![
            TableColumn::new("name", "Name").sortable(true),
            TableColumn::new("status", "Status").width(110.0),
            TableColumn::new("qty", "Qty")
                .sortable(true)
                .align(CellAlign::Right)
                .width(80.0),
        ]
    }

    fn rows() -> Vec<Vec<String>> {
        vec![
            vec!["Alpha".into(), "In transit".into(), "4".into()],
            vec!["Bravo".into(), "Delivered".into(), "12".into()],
            vec!["Charlie".into(), "In transit".into(), "2".into()],
            vec!["Delta".into(), "Packing".into(), "7".into()],
            vec!["Echo".into(), "Delivered".into(), "1".into()],
            vec!["Foxtrot".into(), "In transit".into(), "9".into()],
        ]
    }

    #[derive(Default)]
    struct S {
        rows: Vec<Vec<String>>,
        sort: Option<SortState>,
        selected: Vec<String>,
        loading: bool,
    }

    impl S {
        /// Applies the sort by reordering `rows` (name alphabetical, qty
        /// numeric).
        fn apply(&mut self) {
            if let Some(s) = &self.sort {
                let col = match s.key.as_str() {
                    "qty" => 2usize,
                    _ => 0,
                };
                let numeric = col == 2;
                self.rows.sort_by(|a, b| {
                    let ord = if numeric {
                        a[col]
                            .parse::<u32>()
                            .unwrap_or(0)
                            .cmp(&b[col].parse::<u32>().unwrap_or(0))
                    } else {
                        a[col].cmp(&b[col])
                    };
                    if s.direction == SortDirection::Asc {
                        ord
                    } else {
                        ord.reverse()
                    }
                });
            }
        }
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let all = !s.rows.is_empty() && s.selected.len() == s.rows.len();
        let some = !s.selected.is_empty() && !all;
        table(
            Table::new(cols())
                .height(320.0)
                .row_height(44.0)
                .selectable(true)
                .sort(s.sort.clone())
                .all_selected(all)
                .some_selected(some)
                .loading(s.loading),
            s.rows.len(),
            |s: &S, i| s.rows[i][0].clone(),
            |s: &S, i| s.rows[i].clone(),
            |s: &S, i| s.selected.contains(&s.rows[i][0]),
            |s: &mut S, sort| {
                s.sort = sort;
                s.apply();
            },
            |s: &mut S, id: &str| {
                if let Some(p) = s.selected.iter().position(|x| x == id) {
                    s.selected.remove(p);
                } else {
                    s.selected.push(id.to_string());
                }
            },
            |s: &mut S, all: bool| {
                s.selected.clear();
                if all {
                    for r in &s.rows {
                        s.selected.push(r[0].clone());
                    }
                }
            },
            |_: &mut S| {},
            &t,
        )
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn press(rt: &mut Runtime<S>, key: &str) {
        let b = info(rt, key).rect;
        let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    fn settle(rt: &mut Runtime<S>) {
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
            if !rt.animating {
                break;
            }
        }
    }

    #[test]
    fn the_table_rows_a_header_six_rows_and_a11y_roles() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                rows: rows(),
                ..S::default()
            },
            view,
            (520.0, 420.0),
            env,
        );
        rt.frame(0.0);

        let table = info(&rt, "table");
        assert_eq!(table.role, "table");
        assert_eq!(table.label.as_deref(), Some("Table"));

        let header = info(&rt, "table-header");
        assert_eq!(header.role, "row");
        assert!((header.rect[3] - 44.0).abs() < 0.5, "header 44 tall");
        let name_th = info(&rt, "th-name");
        assert_eq!(name_th.role, "columnheader");
        assert_eq!(name_th.label.as_deref(), Some("Name"));
        assert!(
            (info(&rt, "th-chev-name").opacity - 0.35).abs() < 0.01,
            "a sortable header's chevron rests faint until sorted"
        );

        let row0 = info(&rt, "Alpha");
        assert_eq!(row0.role, "row");
        assert!((row0.rect[3] - 44.0).abs() < 0.5, "row 44 tall");
        assert!(
            info(&rt, "cell-Alpha-0").role == "gridcell",
            "cells announce gridcell"
        );

        // The header checkbox is mounted (the table is selectable).
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("checkbox"))
        );
    }

    #[test]
    fn pressing_a_sortable_header_cycles_asc_desc_none() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                rows: rows(),
                ..S::default()
            },
            view,
            (520.0, 420.0),
            env,
        );
        rt.frame(0.0);

        press(&mut rt, "th-name");
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.sort,
            Some(SortState {
                key: "name".into(),
                direction: SortDirection::Asc
            })
        );
        settle(&mut rt);
        assert_eq!(rt.state.rows[0][0], "Alpha", "asc keeps Alpha first");
        assert!(
            info(&rt, "th-label-name").text_color == Some(theme(false).text),
            "the sorted header brightens to the foreground"
        );
        assert!(
            (info(&rt, "th-chev-name").opacity - 1.0).abs() < 0.01,
            "the active column's chevron is at full strength"
        );

        press(&mut rt, "th-name");
        settle(&mut rt);
        assert_eq!(
            rt.state.sort,
            Some(SortState {
                key: "name".into(),
                direction: SortDirection::Desc
            })
        );
        assert_eq!(rt.state.rows[0][0], "Foxtrot", "desc puts Foxtrot first");
        assert!(
            (info(&rt, "th-chev-name").opacity - 1.0).abs() < 0.01,
            "the chevron stays bright through the flip"
        );

        press(&mut rt, "th-name");
        settle(&mut rt);
        assert_eq!(rt.state.sort, None, "the third press clears the sort");

        // The numeric column sorts by value, not text: Echo (1) before
        // Bravo (12).
        press(&mut rt, "th-qty");
        settle(&mut rt);
        assert_eq!(rt.state.rows[0][0], "Echo", "qty asc: Echo first");
        press(&mut rt, "th-qty");
        settle(&mut rt);
        assert_eq!(rt.state.rows[0][0], "Bravo", "qty desc: Bravo first");
    }

    #[test]
    fn selecting_rows_survives_a_sort_and_select_all_has_a_mixed_state() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                rows: rows(),
                ..S::default()
            },
            view,
            (520.0, 420.0),
            env,
        );
        rt.frame(0.0);

        // Select Alpha through its row checkbox.
        press(&mut rt, "row-sel-Alpha");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.selected, vec!["Alpha".to_string()]);

        // Sort twice for descending: Alpha moves below Foxtrot, and the
        // selection stays with Alpha.
        press(&mut rt, "th-name");
        settle(&mut rt);
        press(&mut rt, "th-name");
        settle(&mut rt);
        assert!(
            rt.state.selected.contains(&"Alpha".to_string()),
            "the selection survives the sort"
        );
        assert!(
            info(&rt, "Alpha").rect[1] > info(&rt, "Foxtrot").rect[1],
            "Alpha now sits below Foxtrot"
        );

        // Select all through the header checkbox: every row checks.
        press(&mut rt, "th-select");
        settle(&mut rt);
        assert_eq!(rt.state.selected.len(), 6, "select-all checks every row");
        assert!(
            (info(&rt, "check").scale - 1.0).abs() < 0.01,
            "the header check mark is on"
        );

        // One row off: the header checkbox shows the mixed dash.
        press(&mut rt, "row-sel-Alpha");
        settle(&mut rt);
        assert_eq!(rt.state.selected.len(), 5);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("check-dash")),
            "the mixed dash is drawn"
        );
        assert!(
            (info(&rt, "check").scale - 1.0).abs() < 0.01,
            "and the mark stays at full scale"
        );
    }

    #[test]
    fn the_empty_state_shows_and_loading_skeletons_pulse() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                loading: true,
                ..S::default()
            },
            view,
            (520.0, 420.0),
            env,
        );
        rt.frame(0.0);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("table-skeletons"))
        );

        let mut rt = Runtime::new(S::default(), view, (520.0, 420.0), env);
        rt.frame(0.0);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("table-empty"))
        );
        assert!(
            rt.elements()
                .iter()
                .all(|e| e.key.as_deref() != Some("table-skeletons"))
        );
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("No data"), "the empty state renders: {tree}");
    }
}
