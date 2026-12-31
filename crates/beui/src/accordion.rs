//! The beUI `Bouncy Accordion`, ported from React + Motion to a Rune element
//! builder.
//!
//! A single-open accordion whose rows butt into one connected card: gaps and
//! per-corner radii only appear where an open row splits the stack. beUI
//! measures each panel with a `ResizeObserver`, animates its height on a
//! bouncy spring (opening slightly heavier than closing), lets the card
//! resize with the panel so its fill never snaps ahead, and moves the rows
//! below on a shared layout spring — Framer's `layout="position"` trick. Rune
//! covers the panel with [`El::animated_height_auto`] (0 ↔ intrinsic height,
//! clipped while in flight, exact `0` when closed) and the reflow rides the
//! same analytic relayout in lockstep, so the rows below need no separate
//! flight of their own; the 12 pt separation margins and the 28 pt group
//! corners spring on the subtree's motion spring, matching beUI's
//! `ROW_TRANSITION`. The chevron turn keeps beUI's own lighter spring, and
//! the description fade maps onto the panel's clip, as in the collapsible
//! port. Without a description a row has no panel at all.
//!
//! State is fully controlled: the caller owns which row is open and receives
//! the next value (row id or `None`) from `on_change`, like beUI's
//! `value` / `onValueChange` pair.

use std::rc::Rc;

use rune::tok::type_;
use rune::{El, Spring, TextStyle, col, el, row, text};

use crate::collapsible::chevron_down;
use crate::theme::BeuiTheme;

/// beUI's `ROW_TRANSITION` — the card corners and the separation margins
/// spring on it (the panel height and the rows below ride the panel's own
/// analytic relayout instead).
const ROW: Spring = Spring::new(0.55, 0.38);
/// beUI's `CONTENT_OPEN_TRANSITION` — the panel growing open.
const CONTENT_OPEN: Spring = Spring::new(0.58, 0.32);
/// beUI's `CLOSE_TRANSITION` — card, panel and rows below share one curve on
/// close so they bounce together.
const CLOSE: Spring = Spring::new(0.55, 0.38);
/// beUI's `CHEVRON_TRANSITION` — the chevron turn.
const CHEVRON: Spring = Spring::new(0.42, 0.28);

/// Card corner radius where a group starts or ends (beUI's animated 28).
const GROUP_RADIUS: f32 = 28.0;
/// Trigger inner radius, concentric with the card's minus a 2 pt inset
/// (`rounded-[14px]`).
const TRIGGER_RADIUS: f32 = 14.0;
/// Trigger height floor (`min-h-[54px]`).
const TRIGGER_MIN_H: f32 = 54.0;
/// Trigger inline padding (`px-5`).
const TRIGGER_PX: f32 = 20.0;
/// Gap between icon, title and chevron (`gap-4`).
const TRIGGER_GAP: f32 = 16.0;
/// Icon slot (`h-7 w-7`).
const ICON: f32 = 28.0;
/// Chevron slot (`h-6 w-6`).
const CHEVRON_SLOT: f32 = 24.0;
/// Separation between an open row and the rest of the stack (`mt-3`).
const SEPARATION: f32 = 12.0;
/// Panel body padding (`px-5 pb-5`).
const BODY_PX: f32 = 20.0;
const BODY_PB: f32 = 20.0;
/// Title (`text-base font-medium leading-6`).
const TITLE: TextStyle = TextStyle {
    size: 16.0,
    weight: 500.0,
    line_height: 24.0,
    tracking: 0.0,
    ..type_::BODY
};
/// Description (`text-sm leading-6 text-muted-foreground`).
const DESCRIPTION: TextStyle = TextStyle {
    size: 14.0,
    weight: 400.0,
    line_height: 24.0,
    tracking: 0.0,
    ..type_::BODY
};

/// One row of [`accordion`] — beUI's `BouncyAccordionItem`.
#[derive(Clone)]
pub struct AccordionItem {
    id: String,
    title: String,
    description: Option<String>,
    icon: Option<El>,
    disabled: bool,
}

impl core::fmt::Debug for AccordionItem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AccordionItem")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("description", &self.description)
            .field("icon", &self.icon.as_ref().map(|_| "<el>"))
            .field("disabled", &self.disabled)
            .finish()
    }
}

impl AccordionItem {
    /// A row with its stable id (the accordion's open value) and trigger title.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> AccordionItem {
        AccordionItem {
            id: id.into(),
            title: title.into(),
            description: None,
            icon: None,
            disabled: false,
        }
    }

    /// Body revealed when the row opens. Without it the row has no panel.
    pub fn description(mut self, description: impl Into<String>) -> AccordionItem {
        self.description = Some(description.into());
        self
    }

    /// Icon shown before the title, drawn at beUI's muted tone.
    pub fn icon(mut self, icon: El) -> AccordionItem {
        self.icon = Some(icon);
        self
    }

    /// Dims the row and blocks its trigger.
    pub fn disabled(mut self, disabled: bool) -> AccordionItem {
        self.disabled = disabled;
        self
    }
}

/// Knobs for [`accordion`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug, Default)]
pub struct Accordion {
    items: Vec<AccordionItem>,
    collapsible: bool,
}

impl Accordion {
    /// An accordion with the given rows, none open.
    pub fn new(items: impl IntoIterator<Item = AccordionItem>) -> Accordion {
        Accordion {
            items: items.into_iter().collect(),
            collapsible: true,
        }
    }

    /// Lets the open row close when its trigger is pressed again (beUI's
    /// `collapsible`). Default on.
    pub fn collapsible(mut self, collapsible: bool) -> Accordion {
        self.collapsible = collapsible;
        self
    }
}

/// The caller-side change handler, shared by every row's trigger: the next
/// open row id, or `None` when all rows close.
type OnChange<S> = Rc<dyn Fn(&mut S, Option<String>)>;

/// Renders a beUI bouncy accordion. `value` is the open row's id (or `None`
/// for none); `on_change` receives the next value after a trigger press —
/// `None` when the open row closes, its id when a row opens. The caller owns
/// the state, exactly like the React controlled `value` / `onValueChange`.
///
/// ```rust,ignore
/// accordion(
///     Accordion::new([AccordionItem::new("brief", "Release Brief").description("…")]),
///     s.open_row.as_deref(),
///     |s: &mut App, v: Option<String>| s.open_row = v,
///     &t,
/// )
/// ```
pub fn accordion<S: 'static>(
    cfg: Accordion,
    value: Option<&str>,
    on_change: impl Fn(&mut S, Option<String>) + 'static,
    t: &BeuiTheme,
) -> El {
    let Accordion { items, collapsible } = cfg;
    let on_change: OnChange<S> = Rc::new(on_change);
    let n = items.len();
    let open_index = items
        .iter()
        .position(|item| value == Some(item.id.as_str()));

    let mut root = col().key("accordion").w_full().motion(ROW);
    for (index, item) in items.into_iter().enumerate() {
        let open = value == Some(item.id.as_str());
        // beUI's group math: the open row splits the stack around itself, so
        // it and the row below it separate from what they touch.
        let previous_is_open = index > 0 && open_index == Some(index - 1);
        let next_is_open = open_index == Some(index + 1);
        let starts_group = open || index == 0 || previous_is_open;
        let ends_group = open || index == n - 1 || next_is_open;
        let separated = index > 0 && (open || previous_is_open);

        root = root.child(row_card::<S>(
            item,
            open,
            starts_group,
            ends_group,
            separated,
            collapsible,
            &on_change,
            t,
        ));
    }
    root
}

/// One accordion row: the connected card, its trigger and its panel.
#[allow(clippy::too_many_arguments)]
fn row_card<S: 'static>(
    item: AccordionItem,
    open: bool,
    starts_group: bool,
    ends_group: bool,
    separated: bool,
    collapsible: bool,
    on_change: &OnChange<S>,
    t: &BeuiTheme,
) -> El {
    let AccordionItem {
        id,
        title,
        description,
        icon,
        disabled,
    } = item;
    let content_key = format!("accordion-content-{id}");
    let on_press = (!disabled).then(|| {
        let on_change = Rc::clone(on_change);
        let was_open = open;
        let id_close = id.clone();
        move |s: &mut S| {
            if was_open {
                if collapsible {
                    on_change(s, None);
                }
            } else {
                on_change(s, Some(id_close.clone()));
            }
        }
    });

    let mut trigger = row()
        .key(format!("accordion-trigger-{id}"))
        .min_h(TRIGGER_MIN_H)
        .w_full()
        .px(TRIGGER_PX)
        .gap(TRIGGER_GAP)
        .radius(TRIGGER_RADIUS)
        .center_y()
        .role("button")
        .label(title.clone())
        .controls(content_key.clone())
        .expanded(open);
    if let Some(icon) = icon {
        trigger = trigger.child(
            el().key(format!("accordion-icon-{id}"))
                .size(ICON, ICON)
                .center()
                .a11y_hidden()
                .child(icon),
        );
    }
    trigger = trigger
        .child(
            text(title.clone())
                .key(format!("accordion-title-{id}"))
                .font(TITLE)
                .color(t.text)
                .grow(1.0)
                .truncate_fade(),
        )
        .child(
            el().key(format!("accordion-chevron-{id}"))
                .a11y_hidden()
                .size(CHEVRON_SLOT, CHEVRON_SLOT)
                .center()
                .rotate(if open { std::f32::consts::PI } else { 0.0 })
                .rotate_motion(CHEVRON)
                .child(chevron_down(
                    format!("accordion-chevron-glyph-{id}"),
                    t.text_secondary,
                )),
        );
    if disabled {
        trigger = trigger.disabled(true);
    } else if let Some(on_press) = on_press {
        trigger = trigger.on_press(on_press);
    }

    let mut card = col()
        .key(format!("accordion-item-{id}"))
        .w_full()
        .fill(t.card)
        .corners([
            if starts_group { GROUP_RADIUS } else { 0.0 },
            if starts_group { GROUP_RADIUS } else { 0.0 },
            if ends_group { GROUP_RADIUS } else { 0.0 },
            if ends_group { GROUP_RADIUS } else { 0.0 },
        ])
        .mt(if separated { SEPARATION } else { 0.0 })
        .child(trigger);
    if disabled {
        card = card.opacity(0.5);
    }
    if let Some(description) = description {
        let spring = if open { CONTENT_OPEN } else { CLOSE };
        let mut panel = col()
            .key(content_key)
            .w_full()
            .role("region")
            .label(title)
            .animated_height_auto(open, spring)
            .child(
                col()
                    .key(format!("accordion-body-{id}"))
                    .w_full()
                    .px(BODY_PX)
                    .pb(BODY_PB)
                    .child(
                        text(description)
                            .key(format!("accordion-desc-{id}"))
                            .font(DESCRIPTION)
                            .color(t.text_secondary)
                            .wrap(),
                    ),
            );
        if !open {
            panel = panel.a11y_hidden();
        }
        card = card.child(panel);
    }
    card
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;
    use crate::theme::theme;

    #[derive(Default)]
    struct S {
        open: Option<String>,
    }

    const IDS: [&str; 4] = ["brief", "checklist", "notes", "ship"];

    fn items() -> Vec<AccordionItem> {
        vec![
            AccordionItem::new("brief", "Release Brief")
                .description("Collect launch notes, owners, and risks in one compact handoff."),
            AccordionItem::new("checklist", "Launch Checklist")
                .description("Verify copy, links, and rollback steps without leaving the queue."),
            AccordionItem::new("notes", "Campaign Notes").disabled(true),
            AccordionItem::new("ship", "Ship Build")
                .description("Track the current artifact, deploy status, and final sign-off."),
        ]
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col().w_full().h_full().fill(t.bg).pt(20.0).child(
            accordion(
                Accordion::new(items()),
                s.open.as_deref(),
                |s: &mut S, v: Option<String>| s.open = v,
                &t,
            )
            .w(360.0),
        )
    }

    /// The same accordion with the open row pinned shut (beUI's
    /// `collapsible(false)`).
    fn view_pinned(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col().w_full().h_full().fill(t.bg).pt(20.0).child(
            accordion(
                Accordion::new(items()).collapsible(false),
                s.open.as_deref(),
                |s: &mut S, v: Option<String>| s.open = v,
                &t,
            )
            .w(360.0),
        )
    }

    fn listed(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        listed(rt, key)
            .unwrap_or_else(|| panic!("{key} is not mounted"))
            .rect
    }

    fn margin_top(rt: &Runtime<S>, key: &str) -> f32 {
        listed(rt, key).unwrap().margin[1]
    }

    fn press(rt: &mut Runtime<S>, key: &str) {
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("{key} is not pressable"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    fn settle(rt: &mut Runtime<S>) {
        for _ in 0..45 {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn closed_rows_butt_into_one_card_and_an_open_row_splits_the_stack() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 480.0), env);
        rt.frame(0.0);

        // Nothing open: no separation margins anywhere, and the rows stack flush.
        for id in IDS {
            assert_eq!(
                margin_top(&rt, &format!("accordion-item-{id}")),
                0.0,
                "{id} carries no separation while closed"
            );
            let trigger = listed(&rt, &format!("accordion-trigger-{id}")).unwrap();
            assert_eq!(trigger.role, "button");
            assert_eq!(trigger.expanded, Some(false));
        }
        let top = rect(&rt, "accordion-item-brief");
        let bottom = rect(&rt, "accordion-item-ship");
        let stacked: f32 = [
            top,
            rect(&rt, "accordion-item-checklist"),
            rect(&rt, "accordion-item-notes"),
        ]
        .iter()
        .map(|r| r[3])
        .sum();
        assert!(
            (bottom[1] - (top[1] + stacked)).abs() < 0.5,
            "the rows form one connected card: {top:?} … {bottom:?}"
        );

        // Open the second row: it separates from its neighbours on both sides.
        press(&mut rt, "accordion-trigger-checklist");
        settle(&mut rt);

        assert_eq!(margin_top(&rt, "accordion-item-brief"), 0.0);
        assert_eq!(
            margin_top(&rt, "accordion-item-checklist"),
            SEPARATION,
            "the open row drops out of the stack"
        );
        assert_eq!(
            margin_top(&rt, "accordion-item-notes"),
            SEPARATION,
            "the row after the open one separates too"
        );
        assert_eq!(margin_top(&rt, "accordion-item-ship"), 0.0);

        let panel = listed(&rt, "accordion-content-checklist").expect("the open row has a panel");
        assert_eq!(panel.role, "region");
        assert!(
            panel.rect[3] > 30.0,
            "the panel grew open: {:?}",
            panel.rect
        );
        let body_full = listed(&rt, "accordion-body-checklist").unwrap().rect[3];
        assert!(
            (listed(&rt, "accordion-body-checklist").unwrap().visible[3] - body_full).abs() < 0.5,
            "the settled panel shows its whole description"
        );
        assert!(
            (rect(&rt, "accordion-content-brief")[3]) < 0.5,
            "a closed row's panel folds flush"
        );
        assert!(
            listed(&rt, "accordion-content-notes").is_none(),
            "a row without a description has no panel"
        );
        assert_eq!(
            listed(&rt, "accordion-trigger-checklist").unwrap().expanded,
            Some(true)
        );

        // The open row sits one margin below the rows above it, and the rows
        // below the new gap stay flush with each other.
        let brief = rect(&rt, "accordion-item-brief");
        let checklist = rect(&rt, "accordion-item-checklist");
        let notes = rect(&rt, "accordion-item-notes");
        let ship_y = rect(&rt, "accordion-item-ship")[1];
        assert!(
            (checklist[1] - (brief[1] + brief[3] + SEPARATION)).abs() < 0.5,
            "the open row sits one margin below the rows above it"
        );
        assert!(
            (ship_y - (notes[1] + notes[3])).abs() < 0.5,
            "rows below the gap stay flush with each other"
        );
        assert!(
            panel.rect[3] > SEPARATION,
            "the panel contributed real height"
        );

        // The disabled row never opens.
        press(&mut rt, "accordion-trigger-notes");
        rt.frame(1.0 / 60.0);
        assert!(
            listed(&rt, "accordion-content-notes").is_none(),
            "a disabled row has no panel to open"
        );
        let dimmed = listed(&rt, "accordion-item-notes").unwrap();
        assert!((dimmed.opacity - 0.5).abs() < 0.01, "beUI's opacity-50 dim");
        assert!(
            listed(&rt, "accordion-trigger-notes").unwrap().disabled,
            "and the trigger reports disabled"
        );
    }

    #[test]
    fn rows_below_glide_down_with_the_panel_mid_flight() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 480.0), env);
        rt.frame(0.0);
        let ship_before = rect(&rt, "accordion-item-ship")[1];

        press(&mut rt, "accordion-trigger-checklist");
        rt.frame(1.0 / 60.0);
        let ship_mid = rect(&rt, "accordion-item-ship")[1];
        let panel_mid = rect(&rt, "accordion-content-checklist")[3];
        assert!(
            ship_mid > ship_before && ship_mid < ship_before + 100.0,
            "the rows below are already gliding: {ship_before} → {ship_mid}"
        );
        assert!(
            panel_mid > 1.0 && panel_mid < 60.0,
            "the panel is mid-open: {panel_mid}"
        );
        assert!(
            listed(&rt, "accordion-body-checklist").unwrap().visible[3]
                < listed(&rt, "accordion-body-checklist").unwrap().rect[3],
            "the panel clips its body while it grows"
        );

        settle(&mut rt);
        let ship_after = rect(&rt, "accordion-item-ship")[1];
        let panel_h = rect(&rt, "accordion-content-checklist")[3];
        assert!(
            (ship_after - ship_before - (panel_h + 2.0 * SEPARATION)).abs() < 1.0,
            "the row below lands one panel plus both margins lower: {ship_before} → {ship_after}"
        );
    }

    #[test]
    fn pressing_another_row_moves_the_open_one_and_the_open_row_can_close() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 480.0), env);
        rt.frame(0.0);

        press(&mut rt, "accordion-trigger-brief");
        settle(&mut rt);
        assert!(rect(&rt, "accordion-content-brief")[3] > 30.0);
        assert!(
            rect(&rt, "accordion-content-checklist")[3] < 0.5,
            "only the pressed row opens"
        );

        // Moving the open row: the old panel folds shut, the new one grows.
        press(&mut rt, "accordion-trigger-ship");
        for _ in 0..2 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            listed(&rt, "accordion-body-brief").unwrap().visible[3]
                < listed(&rt, "accordion-body-brief").unwrap().rect[3],
            "the outgoing panel folds"
        );
        settle(&mut rt);
        assert!(
            rect(&rt, "accordion-content-brief")[3] < 0.5,
            "the old panel closed flush"
        );
        assert!(
            rect(&rt, "accordion-content-ship")[3] > 30.0,
            "the new panel opened"
        );
        assert_eq!(
            listed(&rt, "accordion-trigger-brief").unwrap().expanded,
            Some(false)
        );
        assert_eq!(
            listed(&rt, "accordion-trigger-ship").unwrap().expanded,
            Some(true)
        );

        // Pressing the open row again closes it.
        press(&mut rt, "accordion-trigger-ship");
        settle(&mut rt);
        assert!(rect(&rt, "accordion-content-ship")[3] < 0.5);
        assert_eq!(
            listed(&rt, "accordion-trigger-ship").unwrap().expanded,
            Some(false)
        );
    }

    #[test]
    fn a_pinned_accordion_never_closes_its_open_row() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                open: Some("brief".into()),
            },
            view_pinned,
            (420.0, 480.0),
            env,
        );
        rt.frame(0.0);
        settle(&mut rt);
        let open_h = rect(&rt, "accordion-content-brief")[3];
        assert!(open_h > 30.0, "the pinned row starts open");

        press(&mut rt, "accordion-trigger-brief");
        settle(&mut rt);
        assert!(
            (rect(&rt, "accordion-content-brief")[3] - open_h).abs() < 0.5,
            "collapsible(false) keeps the row open"
        );
        assert_eq!(
            listed(&rt, "accordion-trigger-brief").unwrap().expanded,
            Some(true)
        );
    }
}
