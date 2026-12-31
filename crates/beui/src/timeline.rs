//! The beUI `Timeline`, ported from React + Motion to a Rune element builder.
//!
//! beUI stages a horizontal track of dated cards around one focused card: the
//! focused one sits at full size while its neighbours shrink to 0.72 and dim
//! behind a veil in the stage colour, groups of ticks sit in the gaps, each
//! year's numeral drifts past on a 0.5× parallax layer behind the cards, a
//! hairline playhead hangs down the middle, and the whole track is a drag
//! surface — press and drag with a 4 pt click slop, flick with momentum,
//! rubber-band past either end, and settle onto an event on the
//! component-local `GLIDE_SPRING` (stiffness 120, damping 24, mass 1).
//!
//! Rune folds almost all of that into its scroll pipeline. The stage is an
//! [`El::scroll_x`] viewport with mouse drag-to-scroll opted in
//! ([`El::scroll_mouse_drag`]), which shares the touch physics — elastic
//! rubber-band and rebound, click-to-catch while coasting, and plain clicks on
//! child cards surviving the 4 pt slop, exactly beUI's `DRAG_THRESHOLD` — and
//! carries CSS scroll snap (`ScrollSnapType::x_mandatory()` with
//! [`ScrollSnapAlign::Center`] on each card), so a coast settles onto an event
//! without a step the way beUI's `animate(scroll, to, spring)` did; Rune's
//! fling replaces beUI's hand-rolled flick projection, and Reduce Motion
//! lands programmatic moves at once, which is beUI's `useReducedMotion`
//! branch natively. What beUI drove from a `useMotionValue` per frame — the
//! neighbours' scale and veil, the year parallax, the tick groups — the port
//! derives per frame from the viewport offset: [`El::on_scroll_offset_state`]
//! mirrors the offset into the caller's state every frame the track moves
//! (cards carry [`El::motion`] `Spring::NONE`, so those per-frame re-solves
//! land at once instead of spring-chasing), and [`El::on_scroll_snap`] fires
//! the caller's `on_change` once per settle with the snapped card's key —
//! beUI's `onValueChange`, committed upfront on click like beUI's
//! `glideTo`. The card edges fade at the stage's left and right 6 %
//! ([`El::scroll_edge_fade`]), matching beUI's clip-path mask. Two pieces map
//! elsewhere: the fan of cables from the stage apexes to the near cards is
//! vector drawing (Rune's Tier 4 `Shape`/`Path` layer), so it ships later;
//! and beUI's non-uniform first gap (one `near` beside the bigger focused
//! card, `step` between the smaller ones further out) becomes one uniform
//! `step`, which keeps every gap positive and the track a plain row of cards
//! the snap solver can line up.

use std::rc::Rc;

use rune::tok::type_;
use rune::{
    Color, Current, El, Key, ScrollSnapAlign, ScrollSnapType, Spring, TextStyle, col, el, row, text,
};

use crate::theme::BeuiTheme;

/// beUI's Timeline glide (lib: stiffness 120, damping 24, mass 1) resolved to
/// Rune's perceptual spring: ω = √120 ≈ 10.954 rad/s, ζ = 24 / 2√120 ≈ 1.0954
/// (slightly overdamped), duration 2π/ω ≈ 0.5735 s, bounce 1/ζ − 1 ≈ −0.0871.
const GLIDE: Spring = Spring::new(0.5735, -0.0871);

/// Neighbours rest at this scale, veiled by [`SIDE_DIM`] (beUI's `SIDE_SCALE`
/// and `SIDE_DIM`); the focused card sits at full strength.
const SIDE_SCALE: f32 = 0.72;
const SIDE_DIM: f32 = 0.45;

/// Year numerals drift at this fraction of the track speed (beUI's
/// `YEAR_PARALLAX`), inset from the top by this fraction of their font size
/// (`YEAR_INSET`).
const YEAR_PARALLAX: f32 = 0.5;
const YEAR_INSET: f32 = 0.33;

/// Each gap holds this many ticks spread over this fraction of the gap, the
/// middle one taller and brighter; heights are fractions of the card width
/// (beUI's `GAP_TICKS`, `GAP_TICK_SPAN`, `TICK_SHORT`, `TICK_TALL`).
const GAP_TICKS: usize = 5;
const GAP_TICK_SPAN: f32 = 0.7;
const TICK_SHORT: f32 = 0.13;
const TICK_TALL: f32 = 0.2;

/// Card rim (beUI's `rounded-3xl`) and the media well inside it
/// (`rounded-2xl`).
const CARD_RADIUS: f32 = 24.0;
const MEDIA_RADIUS: f32 = 16.0;

/// Date line (`text-xs`) and card heading (`text-base font-medium
/// tracking-tight`). The meta line is caller-provided and styles itself.
const DATE: TextStyle = TextStyle {
    size: 12.0,
    line_height: 16.0,
    ..type_::BODY
};
const HEADING: TextStyle = TextStyle {
    size: 16.0,
    weight: 500.0,
    line_height: 24.0,
    tracking: -0.2,
    ..type_::BODY
};

/// Short month names for beUI's default date label (`Mar 4 ’24`).
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One event on the track, shown as a card.
#[derive(Clone)]
pub struct TimelineEvent {
    /// Stable identity, used for the element key, focus and the settle report
    /// (beUI's `id`).
    pub id: String,
    /// ISO date (`YYYY-MM-DD`), read in UTC (beUI's `date`). The card formats
    /// it as `Mar 4 ’24` and the year numerals as `’24`.
    pub date: String,
    /// Card heading under the date, cut to one line (beUI's `title`).
    pub title: String,
    /// Visual shown inside the card. Keep it non-interactive: the card itself
    /// is the button (beUI's `media`).
    pub media: Option<El>,
    /// Footer line under the media: a stat, a tag, a reaction count (beUI's
    /// `meta`).
    pub meta: Option<El>,
}

impl TimelineEvent {
    /// A dated, titled event with no media or meta.
    pub fn new(id: impl Into<String>, date: impl Into<String>, title: impl Into<String>) -> Self {
        TimelineEvent {
            id: id.into(),
            date: date.into(),
            title: title.into(),
            media: None,
            meta: None,
        }
    }

    /// Sets the visual inside the card.
    pub fn media(mut self, media: El) -> Self {
        self.media = Some(media);
        self
    }

    /// Sets the footer line under the media.
    pub fn meta(mut self, meta: El) -> Self {
        self.meta = Some(meta);
        self
    }

    /// `(year, month 1..=12, day)` parsed from the ISO date; `(0, 0, 0)` when
    /// it doesn't parse, so a malformed date still renders, just unlabelled.
    fn parts(&self) -> (i32, usize, u32) {
        let nums: Vec<i64> = self
            .date
            .split('-')
            .filter_map(|p| p.trim().parse::<i64>().ok())
            .collect();
        if nums.len() < 3 {
            return (0, 0, 0);
        }
        let (y, m, d) = (nums[0], nums[1], nums[2]);
        (
            y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            m.clamp(1, 12) as usize,
            d.clamp(1, 31) as u32,
        )
    }

    /// beUI's default date label: `Mar 4 ’24`.
    fn date_label(&self) -> String {
        let (y, m, d) = self.parts();
        format!("{} {} ’{}", MONTHS[m - 1], d, format_year_tail(y))
    }

    /// beUI's default year numeral: `’24`.
    fn year_label(&self) -> String {
        format!("’{}", format_year_tail(self.parts().0))
    }
}

/// The last two digits of a year, zero-padded (`2026` → `26`, `87` → `87`).
fn format_year_tail(year: i32) -> String {
    let tail = year.rem_euclid(100);
    format!("{tail:02}")
}

/// Knobs for [`timeline`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct Timeline {
    events: Vec<TimelineEvent>,
    /// Card width in points at full size; shrinks to fit the stage (beUI's
    /// `itemWidth`, default 340).
    item_width: f32,
    /// Stage height in points (beUI's `height`, default 600).
    height: f32,
    /// The stage's laid-out width. beUI measures its container with a
    /// `ResizeObserver`; a Rune builder needs the number instead — hand it
    /// the width you give the stage.
    stage_width: f32,
    /// Large year numerals drifting behind the cards (beUI's `years`).
    years: bool,
    /// A group of ticks in each gap between cards (beUI's `ruler`).
    ruler: bool,
    /// Accessible name for the timeline (beUI's `aria-label`).
    label: String,
    /// The sr-only hint under the stage (beUI's `labels.hint`).
    hint: String,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            events: Vec::new(),
            item_width: 340.0,
            height: 600.0,
            stage_width: 0.0,
            years: true,
            ruler: true,
            label: "Timeline".into(),
            hint: "Use the left and right arrow keys to move between events.".into(),
        }
    }
}

impl Timeline {
    /// A timeline of the given events, focused on the first one.
    pub fn new(events: impl IntoIterator<Item = TimelineEvent>) -> Timeline {
        Timeline {
            events: events.into_iter().collect(),
            ..Timeline::default()
        }
    }

    /// Sets the full-size card width (beUI's `itemWidth`).
    pub fn item_width(mut self, item_width: f32) -> Timeline {
        self.item_width = item_width;
        self
    }

    /// Sets the stage height (beUI's `height`).
    pub fn height(mut self, height: f32) -> Timeline {
        self.height = height;
        self
    }

    /// Sets the stage's laid-out width (beUI measures its container; the port
    /// takes the number).
    pub fn stage_width(mut self, stage_width: f32) -> Timeline {
        self.stage_width = stage_width;
        self
    }

    /// Whether the year numerals drift behind the cards (beUI's `years`).
    pub fn years(mut self, years: bool) -> Timeline {
        self.years = years;
        self
    }

    /// Whether each gap carries a tick group (beUI's `ruler`).
    pub fn ruler(mut self, ruler: bool) -> Timeline {
        self.ruler = ruler;
        self
    }

    /// Sets the accessible name (beUI's `aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Timeline {
        self.label = label.into();
        self
    }

    /// Sets the sr-only hint (beUI's `labels.hint`).
    pub fn hint(mut self, hint: impl Into<String>) -> Timeline {
        self.hint = hint.into();
        self
    }
}

/// A year numeral's stage position: beUI centers the first event's year on
/// card 0 (`position 0`) and each later year on the boundary before its first
/// event (`i − 0.5`).
struct YearMark {
    key: i32,
    label: String,
    position: f32,
}

/// Renders a beUI timeline. `scroll` is the caller's mirror of the track
/// position in events — [`timeline`] reports every frame the viewport moves
/// through `on_scroll`, and the caller hands the value back here so the
/// neighbours' scale, veil, year parallax and tick groups re-solve in step.
/// `on_change` receives the settled event's index whenever the track snaps
/// onto a different card (beUI's `onValueChange`), and a card's own press
/// commits it upfront the way beUI's `glideTo` does.
///
/// ```rust,ignore
/// timeline(
///     Timeline::new(events).stage_width(560.0).height(420.0),
///     s.tl_scroll,
///     |s: &mut App, v: f32| s.tl_scroll = v,
///     |s: &mut App, i: usize| s.tl_pick = i,
///     &t,
/// )
/// ```
pub fn timeline<S: 'static>(
    cfg: Timeline,
    scroll: f32,
    on_scroll: impl Fn(&mut S, f32) + 'static,
    on_change: impl Fn(&mut S, usize) + 'static,
    t: &BeuiTheme,
) -> El {
    let Timeline {
        events,
        item_width,
        height,
        stage_width,
        years,
        ruler,
        label,
        hint,
    } = cfg;
    let n = events.len();
    if n == 0 {
        return el().key("timeline");
    }
    let last = n - 1;

    // beUI's geometry: the card shrinks to fit the stage (a third of it on
    // wide windows, more on phones), and one gap runs everywhere.
    let stage_w = if stage_width.is_finite() && stage_width > 0.0 {
        stage_width
    } else {
        640.0
    };
    let card_w = item_width.min(stage_w * if stage_w < 640.0 { 0.58 } else { 0.36 });
    let gap = (card_w * 0.22).clamp(40.0, 72.0);
    let step = card_w * SIDE_SCALE + gap;
    // Lead-in and tail-out pads, so card 0 and the last card can both center:
    // content width is `stage_w + last * step` and centering card i is offset
    // `i * step`, exactly.
    let pad = (stage_w - card_w) / 2.0;
    let content_w = stage_w + last as f32 * step;

    // Card height: header (12 + 16 + 24 + 8), the 16:10 media well, then the
    // meta row or its 8 pt stub.
    let media_h = card_w * 10.0 / 16.0;
    let meta_h = 40.0;
    let card_h = |media: bool, meta: bool| {
        60.0 + if media { media_h } else { 0.0 } + if meta { meta_h } else { 8.0 }
    };

    let scale_of = |o: f32| 1.0 - (1.0 - SIDE_SCALE) * o.abs().min(1.0);
    let dim_of = |o: f32| SIDE_DIM * o.abs().min(1.0);

    let on_scroll = Rc::new(on_scroll);
    let on_change = Rc::new(on_change);

    // Year marks: one per year change across the events.
    let marks: Vec<YearMark> = if years {
        let mut out: Vec<YearMark> = Vec::new();
        let mut previous: Option<i32> = None;
        for (i, ev) in events.iter().enumerate() {
            let year = ev.parts().0;
            if previous == Some(year) {
                continue;
            }
            previous = Some(year);
            out.push(YearMark {
                key: year,
                label: ev.year_label(),
                position: if i == 0 { 0.0 } else { i as f32 - 0.5 },
            });
        }
        out
    } else {
        Vec::new()
    };

    // ── The fixed stage layers (years, playhead, ruler), then the viewport ──
    let year_font = height * 0.2;
    let mut stage = el()
        .key("timeline")
        .role("group")
        .label(label)
        .w(stage_w)
        .h(height)
        // The sr-only hint: out of the paint (opacity 0, pinned to the
        // stage's top-left so it takes no flow room) but still readable by
        // assistive tech, which is the whole point of beUI's hint paragraph.
        .child(
            text(hint.clone())
                .key("timeline-hint")
                .font(type_::BODY)
                .color(t.text)
                .absolute(0.0, 0.0)
                .opacity(0.0),
        );

    if !marks.is_empty() {
        let mut layer = col()
            .key("timeline-years")
            .absolute(0.0, 0.0)
            .w(stage_w)
            .h(height)
            .a11y_hidden();
        for mark in &marks {
            // The container spans the stage, so centering the numeral inside
            // puts its centre on `stage_w / 2 + (pos − scroll) × step × 0.5`.
            layer = layer.child(
                el().key(format!("timeline-year-{}", mark.key))
                    .absolute(
                        (mark.position - scroll) * step * YEAR_PARALLAX,
                        YEAR_INSET * year_font,
                    )
                    .w(stage_w)
                    .h(year_font)
                    .center()
                    .motion(Spring::NONE)
                    .child(
                        text(mark.label.clone())
                            .font(TextStyle {
                                size: year_font,
                                weight: 500.0,
                                line_height: year_font,
                                tracking: -0.05 * year_font,
                                ..type_::BODY
                            })
                            .color(t.text.alpha(0.06)),
                    ),
            );
        }
        stage = stage.child(layer);
    }

    // The playhead: a 1 pt line down the middle, fading at both ends.
    stage = stage.child(
        el().key("timeline-playhead")
            .a11y_hidden()
            .absolute(stage_w / 2.0 - 0.5, 0.0)
            .w(1.0)
            .h(height)
            .linear_gradient(
                180.0,
                [
                    (0.0, Color::TRANSPARENT),
                    (0.06, t.text.alpha(0.8)),
                    (0.94, t.text.alpha(0.8)),
                    (1.0, Color::TRANSPARENT),
                ],
            ),
    );

    if ruler && n > 1 {
        let mut layer = col()
            .key("timeline-ruler")
            .absolute(0.0, 0.0)
            .w(stage_w)
            .h(height)
            .a11y_hidden();
        let middle = (GAP_TICKS - 1) / 2;
        for g in 0..last {
            // Midway between the scaled cards' facing edges (beUI's
            // `GapTicks`), in stage coordinates.
            let right = stage_w / 2.0
                + (g as f32 - scroll) * step
                + card_w * scale_of(g as f32 - scroll) / 2.0;
            let left = stage_w / 2.0 + (g as f32 + 1.0 - scroll) * step
                - card_w * scale_of(g as f32 + 1.0 - scroll) / 2.0;
            let mid = (right + left) / 2.0;
            let mut group = row()
                .key(format!("timeline-ticks-{g}"))
                .absolute(mid - gap * GAP_TICK_SPAN / 2.0, height / 2.0)
                .h(card_w * TICK_TALL)
                .motion(Spring::NONE)
                .center_y();
            for i in 0..GAP_TICKS {
                let tall = i == middle;
                group = group.child(
                    el().key(format!("timeline-tick-{g}-{i}"))
                        .w(1.0)
                        .h(card_w * if tall { TICK_TALL } else { TICK_SHORT })
                        .radius(0.5)
                        .fill(t.text.alpha(if tall { 0.45 } else { 0.25 }))
                        .center_y(),
                );
            }
            layer = layer.child(group);
        }
        stage = stage.child(layer);
    }

    // ── The viewport: the track of cards, dragged, flicked and snapped ──
    let mut track = row().key("timeline-track").w(content_w).h_full();
    for (i, ev) in events.iter().enumerate() {
        let o = i as f32 - scroll;
        let active = i == ((scroll.round() as i64).clamp(0, last as i64) as usize);
        let ch = card_h(ev.media.is_some(), ev.meta.is_some());
        let date_label = ev.date_label();
        let name = format!("{} {}", date_label, ev.title);
        let key = format!("tl-card-{}", ev.id);

        let mut card = col()
            .key(key.clone())
            .absolute(pad + i as f32 * step, (height - ch) / 2.0)
            .w(card_w)
            .h(ch)
            .radius(CARD_RADIUS)
            .clip_rounded(CARD_RADIUS)
            .fill(t.card)
            .border(1.0, t.card_border)
            // beUI drives every card from one MotionValue, so the presented
            // scale and veil track the offset with no spring of their own.
            .motion(Spring::NONE)
            .scroll_snap_align(ScrollSnapAlign::Center)
            .role("button")
            .label(name.clone())
            .scale(scale_of(o))
            .focusable(true)
            .items_center();
        if active {
            card = card.current(Current::Step);
        }

        card = card
            .child(
                col()
                    .key(format!("{key}-head"))
                    .w_full()
                    .px(14.0)
                    .pt(12.0)
                    .pb(8.0)
                    .child(
                        text(date_label.clone())
                            .key(format!("{key}-date"))
                            .font(DATE)
                            .color(t.text_secondary),
                    )
                    .child(
                        text(ev.title.clone())
                            .key(format!("{key}-title"))
                            .font(HEADING)
                            .color(t.text)
                            .truncate(),
                    ),
            )
            .child(
                el().key(format!("{key}-media"))
                    .w_full()
                    .px(8.0)
                    .h(media_h)
                    .child(
                        el().key(format!("{key}-well"))
                            .w_full()
                            .h_full()
                            .radius(MEDIA_RADIUS)
                            .clip_rounded(MEDIA_RADIUS)
                            .fill(t.bg)
                            .border(1.0, t.card_border)
                            .center()
                            .child(ev.media.clone().unwrap_or_else(el)),
                    ),
            );
        card = if let Some(meta) = ev.meta.clone() {
            card.child(
                row()
                    .key(format!("{key}-meta"))
                    .w_full()
                    .px(14.0)
                    .py(10.0)
                    .gap(6.0)
                    .center_y()
                    .child(meta),
            )
        } else {
            card.child(el().key(format!("{key}-meta-stub")).w_full().h(8.0))
        };

        // The stage-colour veil: beUI dims by covering the card rather than
        // fading it, so it stays solid and nothing shows through.
        card = card.child(
            el().key(format!("{key}-veil"))
                .a11y_hidden()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(t.bg)
                .opacity(dim_of(o)),
        );

        // Press: commit upfront (beUI's glideTo commits before the spring
        // runs), then glide the viewport so the card centers.
        let on_press_change = Rc::clone(&on_change);
        let target = i;
        card = card.on_press(move |s: &mut S, tx: &mut rune::Tx| {
            on_press_change(s, target);
            tx.scroll_to_with("timeline-track", target as f32 * step, 0.0, GLIDE);
        });

        // Arrows, Home and End move the selection and the focus with it.
        let on_change = Rc::clone(&on_change);
        let ids: Vec<String> = events.iter().map(|e| format!("tl-card-{}", e.id)).collect();
        card = card.on_key(move |s: &mut S, ev: &rune::KeyEvent, tx: &mut rune::Tx| {
            let next = match ev.key {
                Key::Right => Some(i + 1),
                Key::Left => Some(i.wrapping_sub(1).min(last)),
                Key::Home => Some(0),
                Key::End => Some(last),
                _ => None,
            };
            let Some(next) = next else { return false };
            let next = next.min(last);
            if next == i {
                return true;
            }
            on_change(s, next);
            tx.scroll_to_with("timeline-track", next as f32 * step, 0.0, GLIDE);
            tx.focus(ids[next].clone(), true);
            true
        });

        track = track.child(card);
    }

    let on_scroll = Rc::clone(&on_scroll);
    let on_change = Rc::clone(&on_change);
    let viewport = row()
        .key("timeline-viewport")
        .absolute(0.0, 0.0)
        .w(stage_w)
        .h(height)
        .scroll_x()
        .scroll_mouse_drag(true)
        .scroll_snap_type(ScrollSnapType::x_mandatory())
        .scroll_edge_fade(stage_w * 0.06)
        .on_scroll_offset_state(move |s: &mut S, pos, _tx| {
            on_scroll(s, pos.offset[0] / step);
        })
        .on_scroll_snap(move |s: &mut S, key| {
            // `tl-card-<id>` → the event index: beUI's onValueChange, once per
            // settle, never mid-drag or mid-glide.
            if let Some(key) = key
                && let Some(id) = key.strip_prefix("tl-card-")
                && let Some(i) = events.iter().position(|e| e.id == id)
            {
                on_change(s, i);
            }
        })
        .child(track);

    stage.child(viewport)
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, KeyEvent, Mods, Runtime};

    use super::*;
    use crate::theme::theme;

    /// Three events, short names, no media — geometry stays simple.
    fn events() -> Vec<TimelineEvent> {
        vec![
            TimelineEvent::new("beta", "2025-06-12", "Private beta opens"),
            TimelineEvent::new("android", "2025-08-03", "Lumen for Android"),
            TimelineEvent::new("two", "2026-08-05", "Lumen 2.0"),
        ]
    }

    #[derive(Default)]
    struct S {
        scroll: f32,
        pick: usize,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        timeline(
            Timeline::new(events()).stage_width(520.0).height(420.0),
            s.scroll,
            |s: &mut S, v: f32| s.scroll = v,
            |s: &mut S, i: usize| s.pick = i,
            &t,
        )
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
        // Neighbours poke past the stage edge; press the visible part.
        let x = (b[0] + b[2] / 2.0)
            .clamp(2.0, STAGE_W - 2.0)
            .max(b[0] + 2.0)
            .min(b[0] + b[2] - 2.0);
        let y = b[1] + b[3] / 2.0;
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    fn settle(rt: &mut Runtime<S>) {
        for _ in 0..180 {
            rt.frame(1.0 / 60.0);
            if !rt.animating {
                break;
            }
        }
    }

    const STAGE_W: f32 = 520.0;
    /// Narrow-stage branch (`stage < 640` gives the card 58% of the width).
    const CARD_W: f32 = 301.6; // min(340, 520 × 0.58)
    const GAP: f32 = 66.352; // clamp(301.6 × 0.22, 40, 72)
    const STEP: f32 = CARD_W * 0.72 + GAP; // 283.504
    const PAD: f32 = (STAGE_W - CARD_W) / 2.0; // 109.2

    #[test]
    fn the_stage_rows_cards_years_ticks_and_a_playhead() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);

        let stage = info(&rt, "timeline");
        assert_eq!(stage.role, "group");
        assert_eq!(stage.label.as_deref(), Some("Timeline"));

        // Card 0 starts centered: drawn at the lead pad.
        let beta = rect(&rt, "tl-card-beta");
        assert!(
            (beta[0] - PAD).abs() < 0.5,
            "card 0 centers at offset 0: {} vs {PAD}",
            beta[0]
        );
        assert!((beta[2] - CARD_W).abs() < 0.5, "full-size card width");
        assert!((beta[3] - 68.0).abs() < 0.5, "no media, stub meta: 60 + 8");
        assert!(
            (info(&rt, "tl-card-beta").scale - 1.0).abs() < 0.005,
            "focused card at full scale"
        );
        assert!(
            rt.accessibility_json()
                .to_string()
                .contains("\"current\":\"step\""),
            "the focused card carries aria-current=step"
        );

        // Neighbours rest smaller and veiled behind the stage-colour overlay.
        let android = info(&rt, "tl-card-android");
        assert!(
            (android.scale - SIDE_SCALE).abs() < 0.005,
            "neighbour at SIDE_SCALE: {}",
            android.scale
        );
        assert!(
            (info(&rt, "tl-card-android-veil").opacity - SIDE_DIM).abs() < 0.01,
            "the veil sits at SIDE_DIM: {}",
            info(&rt, "tl-card-android-veil").opacity
        );
        assert!(
            (info(&rt, "tl-card-beta-veil").opacity) < 0.01,
            "the focused card shows no veil"
        );

        // Years, ticks and the playhead are mounted and out of the tree.
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("timeline-year-2025"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("timeline-year-2026"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("timeline-ticks-0"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("timeline-ticks-1"))
        );
        assert_eq!(
            rt.elements()
                .iter()
                .filter(|e| e.key.as_deref() == Some("timeline-tick-0-2"))
                .count(),
            1
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("timeline-playhead"))
        );
        assert!(
            rt.find_all_by_role("group", "Timeline").len() == 1,
            "the stage is in the accessibility tree once"
        );
    }

    #[test]
    fn pressing_a_neighbor_commits_upfront_and_glides_it_to_the_center() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);

        press(&mut rt, "tl-card-android");
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.pick, 1,
            "beUI's glideTo commits the target upfront"
        );

        let mid = info(&rt, "tl-card-android").scale;
        assert!(
            (mid - 1.0).abs() > 0.005 && mid < 1.0,
            "growing toward full scale mid-glide: {mid}"
        );
        settle(&mut rt);

        let android = rect(&rt, "tl-card-android");
        assert!(
            (android[0] - PAD).abs() < 0.5,
            "card 1 lands centered: {} vs {PAD}",
            android[0]
        );
        assert!((info(&rt, "tl-card-android").scale - 1.0).abs() < 0.005);
        assert!((info(&rt, "tl-card-beta").scale - SIDE_SCALE).abs() < 0.005);
        assert!(
            rt.accessibility_json()
                .to_string()
                .matches("\"current\":\"step\"")
                .count()
                == 1,
            "exactly one card carries aria-current=step"
        );
        assert!(
            (rt.state.scroll - 1.0).abs() < 0.01,
            "the mirror tracks: {}",
            rt.state.scroll
        );
    }

    #[test]
    fn dragging_the_track_pans_it_and_release_settles_on_an_event() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);

        // A slow, deliberate one-event drag: down at the stage middle, move
        // left one `step`, release.
        let (x0, y0) = (STAGE_W / 2.0, 210.0);
        rt.pointer_down(x0, y0);
        for i in 1..=12 {
            rt.pointer_move(x0 - STEP * i as f32 / 12.0, y0);
            rt.frame(1.0 / 60.0);
        }
        assert!(
            (rt.state.scroll - 1.0).abs() < 0.1,
            "the track followed the finger: {}",
            rt.state.scroll
        );
        // Hold still so the release carries no velocity: a deliberate drag
        // settles on the event under the center.
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x0 - STEP, y0);
        settle(&mut rt);

        assert_eq!(
            rt.state.pick, 1,
            "the settle reports the event under the center"
        );
        let android = rect(&rt, "tl-card-android");
        assert!(
            (android[0] - PAD).abs() < 0.5,
            "card 1 centered after the drag"
        );
    }

    #[test]
    fn a_hard_flick_coasts_past_the_release_and_snaps_to_an_event() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);

        // Flick hard left: the coast carries well past one event, and the
        // mandatory snap lands on the last card.
        let (x0, y0) = (STAGE_W / 2.0, 210.0);
        rt.pointer_down(x0, y0);
        for i in 1..=4 {
            rt.pointer_move(x0 - i as f32 * 26.0, y0);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x0 - 104.0, y0);
        settle(&mut rt);

        assert_eq!(
            rt.state.pick, 2,
            "the flick coasted to the end: {}",
            rt.state.pick
        );
        let two = rect(&rt, "tl-card-two");
        assert!((two[0] - PAD).abs() < 0.5, "card 2 centered");
    }

    #[test]
    fn dragging_past_the_start_rebounds_to_the_first_event() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);

        // Drag right (backwards) from card 0 — the track rubber-bands and
        // rebounds to the first event.
        let (x0, y0) = (STAGE_W / 2.0, 210.0);
        rt.pointer_down(x0, y0);
        for i in 1..=10 {
            rt.pointer_move(x0 + i as f32 * 18.0, y0);
            rt.frame(1.0 / 60.0);
        }
        rt.pointer_up(x0 + 180.0, y0);
        settle(&mut rt);

        assert_eq!(rt.state.pick, 0, "the rebound lands back on card 0");
        let beta = rect(&rt, "tl-card-beta");
        assert!((beta[0] - PAD).abs() < 0.5, "card 0 centered again");
    }

    #[test]
    fn arrow_keys_move_the_selection_and_the_focus() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);
        rt.try_focus_by_role("button", "Jun 12 ’25 Private beta opens")
            .expect("card 0 is focusable by name");

        rt.key(KeyEvent {
            key: Key::Right,
            mods: Mods::NONE,
        });
        settle(&mut rt);

        assert_eq!(rt.state.pick, 1, "Right moves the selection");
        let android = rect(&rt, "tl-card-android");
        assert!((android[0] - PAD).abs() < 0.5, "card 1 centered");
        assert_eq!(
            rt.presented_focus_key(),
            Some("tl-card-android"),
            "focus followed the selection"
        );

        rt.key(KeyEvent {
            key: Key::Left,
            mods: Mods::NONE,
        });
        settle(&mut rt);
        assert_eq!(rt.state.pick, 0, "Left moves back");
        assert_eq!(
            rt.presented_focus_key(),
            Some("tl-card-beta"),
            "and the focus follows back"
        );

        rt.key(KeyEvent {
            key: Key::End,
            mods: Mods::NONE,
        });
        settle(&mut rt);
        assert_eq!(rt.state.pick, 2, "End jumps to the last event");
    }

    /// The viewport reports its offset every frame the track moves, so the
    /// caller's mirror stays in step even mid-glide.
    #[test]
    fn the_scroll_mirror_tracks_the_glide_frame_by_frame() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (520.0, 460.0), env);
        rt.frame(0.0);

        press(&mut rt, "tl-card-android");
        rt.frame(1.0 / 60.0);
        let first = rt.state.scroll;
        rt.frame(1.0 / 60.0);
        let second = rt.state.scroll;
        assert!(
            second > first && first > 0.0,
            "the mirror advances with the glide: {first} → {second}"
        );
        settle(&mut rt);
        assert!(
            (rt.state.scroll - 1.0).abs() < 0.01,
            "and lands at the target"
        );

        // The offset never moves on its own once settled.
        let before = rt.state.scroll;
        rt.frame(1.0 / 60.0);
        assert!((rt.state.scroll - before).abs() < 1e-4);
    }
}
