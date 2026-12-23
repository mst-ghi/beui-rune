//! The beUI `Animated Pagination`, ported from React + Motion to a Rune
//! element builder.
//!
//! beUI's animated pagination is a row of numbered pills flanked by
//! prev/next chevron buttons: pressing a page moves the current page and one
//! accent pill flies from the old page to the new one — beUI's Framer
//! `layoutId` trick, mirrored with [`El::matched`] under the shared
//! `"pagination-page"` id, the same flight Tabs' indicator and the
//! Breadcrumb page pill take (see `examples/matched`). The chevrons are
//! rebuilt from two rotated bars so no font glyphs are involved; at either
//! end of the range the spent arrow dims and goes inert, and the current
//! page announces itself with `aria-current="page"` via [`Current::Page`].

use std::rc::Rc;

use rune::tok::type_;
use rune::{Color, Current, El, Spring, TextStyle, el, row, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Page pill height (`min-h-8`).
const PAGE_H: f32 = 32.0;
/// Page pill inline padding (`px-3`).
const PAGE_PX: f32 = 12.0;
/// Pill radius — `rounded-full` on the 32 pt row.
const PILL_RADIUS: f32 = 16.0;
/// Arrow button edge (`size-8`).
const ARROW: f32 = 32.0;
/// Gap between pills and arrows (`gap-x-1`).
const GAP: f32 = 4.0;
/// Page and arrow label size (`text-sm font-medium`).
const LABEL: TextStyle = TextStyle {
    size: 14.0,
    weight: 500.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};

/// Knobs for [`pagination`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Pagination {
    pages: Vec<String>,
    arrows: bool,
    spring: Spring,
}

impl Default for Pagination {
    fn default() -> Self {
        Pagination {
            pages: Vec::new(),
            arrows: true,
            spring: motion::SPRINGY,
        }
    }
}

impl Pagination {
    /// A bar with the given page labels, on beUI's default spring.
    pub fn new(pages: impl IntoIterator<Item = impl Into<String>>) -> Pagination {
        Pagination {
            pages: pages.into_iter().map(Into::into).collect(),
            ..Pagination::default()
        }
    }

    /// Shows or hides the flanking prev/next arrows. Default on.
    pub fn arrows(mut self, arrows: bool) -> Pagination {
        self.arrows = arrows;
        self
    }

    /// Overrides the page-pill flight spring.
    pub fn spring(mut self, spring: Spring) -> Pagination {
        self.spring = spring;
        self
    }
}

/// Renders a beUI animated pagination bar. `selected` is the current page
/// index (clamped to the last page); the accent pill glides there from
/// wherever it lived last render. `on_select` receives the pressed page's
/// index — the caller owns the page state, exactly like the React
/// `onPageChange`.
///
/// ```rust,ignore
/// pagination(Pagination::new(["1", "2", "3"]), s.page, |s: &mut App, i| s.page = i, &t)
/// ```
pub fn pagination<S: 'static>(
    cfg: Pagination,
    selected: usize,
    on_select: impl Fn(&mut S, usize) + 'static,
    t: &BeuiTheme,
) -> El {
    let n = cfg.pages.len();
    if n == 0 {
        return el().key("pagination");
    }
    let sel = selected.min(n - 1);
    let on_select: Rc<dyn Fn(&mut S, usize)> = Rc::new(on_select);
    let mut bar = row()
        .key("pagination")
        .role("navigation")
        .label("Pagination")
        .center_y()
        .gap(GAP);
    if cfg.arrows {
        bar = bar.child(arrow::<S>(
            "prev",
            sel.checked_sub(1),
            Rc::clone(&on_select),
            t,
        ));
    }
    for (i, page) in cfg.pages.iter().enumerate() {
        bar = bar.child(page_pill::<S>(
            i,
            page.clone(),
            i == sel,
            n,
            &on_select,
            cfg.spring,
            t,
        ));
    }
    if cfg.arrows {
        let next = sel.checked_add(1).filter(|&to| to < n);
        bar = bar.child(arrow::<S>("next", next, on_select, t));
    }
    bar
}

/// One page pill: a button for the other pages, the current page for the
/// active index. The current page is not pressable — like beUI's selected
/// span — and hosts the shared accent pill that flies here from wherever
/// the page was.
fn page_pill<S: 'static>(
    i: usize,
    label: String,
    current: bool,
    n: usize,
    on_select: &Rc<dyn Fn(&mut S, usize)>,
    spring: Spring,
    t: &BeuiTheme,
) -> El {
    let mut pill = row()
        .key(format!("page-{i}"))
        .h(PAGE_H)
        .px(PAGE_PX)
        .radius(PILL_RADIUS)
        .center_y()
        .position_in_set(i + 1, n);
    if current {
        pill = pill.current(Current::Page).label(label.clone()).child(
            el().key(format!("page-pill-{i}"))
                .matched("pagination-page")
                .matched_in_place()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(PILL_RADIUS)
                .fill(t.accent)
                .matched_motion(spring),
        );
    } else {
        pill = pill
            .role("button")
            .label(label.clone())
            .hover_fill(t.hover)
            .on_press({
                let on_select = Rc::clone(on_select);
                move |s: &mut S| on_select(s, i)
            });
    }
    pill.child(
        text(label)
            .key(format!("page-label-{i}"))
            .font(LABEL)
            .color(if current { t.on_accent } else { t.text_secondary }),
    )
}

/// One flanking arrow button (beUI's previous/next page step). The chevron
/// is rebuilt from two rotated bars so it never depends on font glyphs;
/// past the range edge the arrow dims and goes inert.
fn arrow<S: 'static>(
    key: &'static str,
    target: Option<usize>,
    on_select: Rc<dyn Fn(&mut S, usize)>,
    t: &BeuiTheme,
) -> El {
    let prev = key == "prev";
    let color = if target.is_some() {
        t.text_secondary
    } else {
        t.text_secondary.alpha(0.4)
    };
    let mut btn = el()
        .key(key)
        .size(ARROW, ARROW)
        .radius(10.0)
        .center()
        .child(chevron(key, prev, color));
    if let Some(to) = target {
        btn = btn
            .role("button")
            .label(if prev {
                "Previous page"
            } else {
                "Next page"
            })
            .hover_fill(t.hover)
            .on_press(move |s: &mut S| on_select(s, to));
    }
    btn
}

/// beUI's page-step chevron (`ChevronLeft`/`ChevronRight` at
/// `text-muted-foreground`), rebuilt from two rotated bars.
fn chevron(key: &str, left: bool, color: Color) -> El {
    // An 8 × 12 box; each bar pivots about its own centre by ±45°.
    let (top, bot) = if left {
        (
            -std::f32::consts::FRAC_PI_4,
            std::f32::consts::FRAC_PI_4,
        )
    } else {
        (
            std::f32::consts::FRAC_PI_4,
            -std::f32::consts::FRAC_PI_4,
        )
    };
    let arm = |key: String, y: f32, rad: f32| {
        el().key(key)
            .absolute(0.8, y)
            .size(6.4, 1.6)
            .radius(0.8)
            .fill(color)
            .rotate(rad)
    };
    el().key(format!("{key}-chevron"))
        .size(8.0, 12.0)
        .child(arm(format!("{key}-top"), 3.2, top))
        .child(arm(format!("{key}-bottom"), 7.2, bot))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        page: usize,
    }

    const PAGES: [&str; 5] = ["1", "2", "3", "4", "5"];

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(pagination(
                Pagination::new(PAGES),
                s.page,
                |s: &mut S, i: usize| s.page = i,
                &t,
            ))
    }

    /// The same bar with the flanking arrows turned off.
    fn view_no_arrows(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(pagination(
                Pagination::new(PAGES).arrows(false),
                s.page,
                |s: &mut S, i: usize| s.page = i,
                &t,
            ))
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn mounted(rt: &Runtime<S>, key: &str) -> bool {
        rt.elements()
            .into_iter()
            .any(|e| e.key.as_deref() == Some(key))
    }

    fn pill_of(rt: &Runtime<S>, i: usize) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(format!("page-pill-{i}").as_str()))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        rt.presented(key).unwrap().0
    }

    #[test]
    fn the_bar_rows_arrows_and_pages_with_the_current_one_strong() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S { page: 2 }, view, (420.0, 120.0), env);
        rt.frame(0.0);

        let bar = info(&rt, "pagination");
        assert_eq!(bar.role, "navigation", "the bar announces itself");
        assert_eq!(bar.label.as_deref(), Some("Pagination"));

        // Arrows bracket the page row as 32-point squares.
        let prev = rect(&rt, "prev");
        let next = rect(&rt, "next");
        assert!(
            (prev[2] - 32.0).abs() < 0.5 && (prev[3] - 32.0).abs() < 0.5,
            "the prev arrow is size-8: {:?}",
            prev
        );
        assert!(
            (next[2] - 32.0).abs() < 0.5 && (next[3] - 32.0).abs() < 0.5,
            "the next arrow is size-8: {:?}",
            next
        );
        let mut x = prev[0] + prev[2];
        for i in 0..5 {
            let page = rect(&rt, &format!("page-{i}"));
            assert!(page[0] > x, "page {i} follows the previous slot");
            assert!((page[3] - 32.0).abs() < 0.5, "pills are min-h-8");
            x = page[0] + page[2];
        }
        assert!(next[0] > x, "the next arrow trails the pages");

        let t = crate::theme::theme(false);
        for i in 0..5 {
            let page = info(&rt, &format!("page-{i}"));
            assert_eq!(page.label.as_deref(), Some(PAGES[i]));
            let label = info(&rt, &format!("page-label-{i}"));
            if i == 2 {
                assert_ne!(
                    page.role, "button",
                    "the current page is not a button"
                );
                assert_eq!(
                    label.text_color,
                    Some(t.on_accent),
                    "the current page reads on-accent"
                );
            } else {
                assert_eq!(page.role, "button", "other pages are buttons");
                assert_eq!(
                    label.text_color,
                    Some(t.text_secondary),
                    "page labels read muted"
                );
            }
        }

        // The current page hosts the shared pill and it wears the accent.
        assert!(
            (0..5).all(|i| pill_of(&rt, i).is_some() == (i == 2)),
            "the pill lives only on the current page"
        );
        let pill = info(&rt, "page-pill-2");
        assert_eq!(pill.fill, t.accent, "the pill wears the accent");
        let page = rect(&rt, "page-2");
        assert!(
            (pill.rect[0] - page[0]).abs() < 0.5 && (pill.rect[2] - page[2]).abs() < 0.5,
            "the pill fills its page: {:?} vs {:?}",
            pill.rect,
            page
        );

        let prev_el = info(&rt, "prev");
        assert_eq!(prev_el.role, "button", "the live arrow is a button");
        assert_eq!(prev_el.label.as_deref(), Some("Previous page"));
    }

    #[test]
    fn pressing_a_page_flies_the_accent_pill_there() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 120.0), env);
        rt.frame(0.0);

        let from = rect(&rt, "page-0");
        let to = rect(&rt, "page-3");
        assert!(
            pill_of(&rt, 0).is_some() && pill_of(&rt, 3).is_none(),
            "at rest the pill lives on page 0"
        );

        let (x, y) = rt.find("page-3").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.page, 3, "the press selects page 3");
        assert!(pill_of(&rt, 0).is_none(), "the old pill unmounted");

        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
        }
        let mid = pill_of(&rt, 3).expect("the re-keyed pill mounts on page 3");
        assert!(
            mid.rect[0] > from[0] + 1.0,
            "it left page 0: {} → {}",
            from[0],
            mid.rect[0]
        );

        for _ in 0..120 {
            rt.frame(1.0 / 60.0);
        }
        let done = pill_of(&rt, 3).unwrap();
        assert!(
            (done.rect[0] - to[0]).abs() < 0.5 && (done.rect[2] - to[2]).abs() < 0.5,
            "and lands filling page 3: {:?} vs {:?}",
            done.rect,
            to
        );
    }

    #[test]
    fn the_arrows_step_pages_and_go_inert_at_the_edges() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 120.0), env);
        rt.frame(0.0);

        // At the first page the prev arrow is spent: inert and unpressable.
        assert_ne!(info(&rt, "prev").role, "button", "the spent prev dims");
        let (x, y) = rt.find("prev").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.page, 0, "the spent arrow changes nothing");

        let (x, y) = rt.find("next").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.page, 1, "next steps one page");
        assert_eq!(
            info(&rt, "prev").role, "button",
            "prev wakes up past the first page"
        );

        // Jump to the last page; there next goes spent instead.
        let (x, y) = rt.find("page-4").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.page, 4);
        assert_ne!(info(&rt, "next").role, "button", "the spent next dims");
        let (x, y) = rt.find("next").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.page, 4, "the spent arrow changes nothing");
    }

    #[test]
    fn arrows_off_leaves_just_the_page_row() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_no_arrows, (420.0, 120.0), env);
        rt.frame(0.0);

        assert!(
            !mounted(&rt, "prev") && !mounted(&rt, "next"),
            "no arrows mount"
        );
        for i in 0..5 {
            assert!(mounted(&rt, &format!("page-{i}")), "page {i} stays");
        }
    }
}
