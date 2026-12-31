//! The beUI `Animated Breadcrumb`, ported from React + Motion to a Rune
//! element builder.
//!
//! beUI's breadcrumb is a trail of rounded pills with soft path transitions:
//! ancestor links tint on hover, and the current page reads as the one crumb
//! with the strong text. Rune mirrors the path transition with
//! [`El::matched`]: the page hosts a highlight pill under the shared
//! `"breadcrumb-page"` id, so navigating re-keys the pill into another crumb
//! and it flies across the trail on beUI's spring — the same trick Tabs uses
//! for its indicator (see `examples/matched`). The separators are beUI's
//! chevrons rebuilt from two rotated bars, so no font glyphs are involved.
//!
//! The overflow dropdown that reveals beUI's collapsed ancestors is an
//! overlay (Tier 3): [`Breadcrumb::max_items`] still collapses the trail to
//! the upstream `[first, …, last]` shape, but the ellipsis is a static marker
//! until overlays land.

use std::rc::Rc;

type OnNavigate<S> = Rc<dyn Fn(&mut S, usize) + 'static>;

use rune::tok::type_;
use rune::{Current, El, Spring, TextStyle, el, row, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Crumb pill height (`min-h-8`).
const CRUMB_H: f32 = 32.0;
/// Crumb inline padding (`px-3`).
const CRUMB_PX: f32 = 12.0;
/// Pill radius — `rounded-full` on the 32 pt row.
const PILL_RADIUS: f32 = 16.0;
/// Trail gap between pills and separators (`gap-x-1`).
const GAP: f32 = 4.0;
/// Link and page label size (`text-sm font-medium`).
const LABEL: TextStyle = TextStyle {
    size: 14.0,
    weight: 500.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};

/// Knobs for [`breadcrumb`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Breadcrumb {
    crumbs: Vec<String>,
    max_items: Option<usize>,
    spring: Spring,
}

impl Default for Breadcrumb {
    fn default() -> Self {
        Breadcrumb {
            crumbs: Vec::new(),
            max_items: Some(4),
            spring: motion::SPRINGY,
        }
    }
}

impl Breadcrumb {
    /// A trail with the given crumb labels, on beUI's default spring.
    pub fn new(crumbs: impl IntoIterator<Item = impl Into<String>>) -> Breadcrumb {
        Breadcrumb {
            crumbs: crumbs.into_iter().map(Into::into).collect(),
            ..Breadcrumb::default()
        }
    }

    /// Collapses a trail longer than `max` to the first crumb, a static
    /// ellipsis and the last `max - 2` crumbs — beUI's `maxItems`. `None`
    /// keeps every crumb. Default 4. The dropdown that opens the hidden
    /// ancestors is an overlay (Tier 3) and not ported yet.
    pub fn max_items(mut self, max: Option<usize>) -> Breadcrumb {
        self.max_items = max;
        self
    }

    /// Overrides the page-pill flight spring.
    pub fn spring(mut self, spring: Spring) -> Breadcrumb {
        self.spring = spring;
        self
    }
}

/// Which slots a trail shows: `Some` crumb indices, or `None` for the static
/// ellipsis — beUI's `[first, …, last limit - 2]` collapse.
fn slots(crumbs: usize, max_items: Option<usize>) -> Vec<Option<usize>> {
    let Some(max) = max_items else {
        return (0..crumbs).map(Some).collect();
    };
    let limit = max.max(3);
    if crumbs <= limit {
        return (0..crumbs).map(Some).collect();
    }
    let mut shown = vec![Some(0), None];
    shown.extend((crumbs - (limit - 2)..crumbs).map(Some));
    shown
}

/// Renders a beUI breadcrumb trail. `active` is the index of the current page
/// crumb (beUI's `aria-current="page"`); the highlight pill glides there from
/// wherever it lived last render. `on_navigate` receives the pressed crumb's
/// index — the caller owns the route, exactly like the React `onClick`.
///
/// ```rust,ignore
/// breadcrumb(Breadcrumb::new(["Home", "Library", "Data"]), s.route, |s: &mut App, i| s.route = i, &t)
/// ```
pub fn breadcrumb<S: 'static>(
    cfg: Breadcrumb,
    active: usize,
    on_navigate: impl Fn(&mut S, usize) + 'static,
    t: &BeuiTheme,
) -> El {
    let on_navigate: OnNavigate<S> = Rc::new(on_navigate);
    let mut trail = row()
        .key("breadcrumb")
        .role("navigation")
        .label("Breadcrumb")
        .center_y()
        .gap(GAP);
    for (slot, idx) in slots(cfg.crumbs.len(), cfg.max_items)
        .into_iter()
        .enumerate()
    {
        if slot > 0 {
            trail = trail.child(chevron(slot - 1, t));
        }
        trail = trail.child(match idx {
            Some(i) => {
                let label = cfg.crumbs[i].clone();
                crumb::<S>(
                    i,
                    label,
                    i == active,
                    Rc::clone(&on_navigate),
                    cfg.spring,
                    t,
                )
            }
            None => ellipsis(t),
        });
    }
    trail
}

/// One crumb pill: a link for ancestors, the page for the current one. The
/// page is not pressable — like beUI's `BreadcrumbPage` span — and hosts the
/// shared highlight pill that flies here from wherever navigation was.
fn crumb<S: 'static>(
    i: usize,
    label: String,
    page: bool,
    on_navigate: OnNavigate<S>,
    spring: Spring,
    t: &BeuiTheme,
) -> El {
    let mut crumb = row()
        .key(format!("crumb-{i}"))
        .h(CRUMB_H)
        .px(CRUMB_PX)
        .radius(PILL_RADIUS)
        .center_y();
    if page {
        crumb = crumb.current(Current::Page).label(label.clone()).child(
            el().key(format!("page-pill-{i}"))
                .matched("breadcrumb-page")
                .matched_in_place()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(PILL_RADIUS)
                .fill(t.control_track)
                .matched_motion(spring),
        );
    } else {
        crumb = crumb
            .role("link")
            .label(label.clone())
            .hover_fill(t.hover)
            .on_press(move |s: &mut S| on_navigate(s, i));
    }
    crumb.child(
        text(label)
            .key(format!("crumb-label-{i}"))
            .font(LABEL)
            .color(if page { t.text } else { t.text_secondary }),
    )
}

/// beUI's separator chevron (`ChevronRight` at `text-muted-foreground/50`),
/// rebuilt from two rotated bars so it never depends on font glyphs.
fn chevron(i: usize, t: &BeuiTheme) -> El {
    let color = t.text_secondary.alpha(0.5);
    // An 8 × 12 box; each bar pivots about its own centre by ±45°.
    let arm = |key: &str, y: f32, rad: f32| {
        el().key(key)
            .absolute(0.8, y)
            .size(6.4, 1.6)
            .radius(0.8)
            .fill(color)
            .rotate(rad)
    };
    el().key(format!("separator-{i}"))
        .size(8.0, 12.0)
        .child(arm("chevron-top", 3.2, std::f32::consts::FRAC_PI_4))
        .child(arm("chevron-bottom", 7.2, -std::f32::consts::FRAC_PI_4))
}

/// beUI's overflow marker — the `Ellipsis` icon as three quiet dots. The
/// dropdown it opens in beUI needs overlay anchors (Tier 3).
fn ellipsis(t: &BeuiTheme) -> El {
    let dot = |i: usize| {
        el().key(format!("dot-{i}"))
            .size(3.2, 3.2)
            .radius(1.6)
            .fill(t.text_secondary)
    };
    el().key("breadcrumb-ellipsis")
        .h(CRUMB_H)
        .px(7.0)
        .center_y()
        .child(
            row()
                .gap(3.0)
                .center_y()
                .child(dot(0))
                .child(dot(1))
                .child(dot(2)),
        )
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        route: usize,
    }

    const PATH: [&str; 4] = ["Station", "Fleet", "Cores", "Specs"];

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(breadcrumb(
                Breadcrumb::new(PATH).max_items(None),
                s.route,
                |s: &mut S, i: usize| s.route = i,
                &t,
            ))
    }

    /// The default-`max_items` trail over five crumbs: first, ellipsis, last two.
    fn view_five(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(breadcrumb(
                Breadcrumb::new(["Alpha", "Beta", "Gamma", "Delta", "Eps"]),
                s.route,
                |s: &mut S, i: usize| s.route = i,
                &t,
            ))
    }

    /// The same trail with collapsing disabled.
    fn view_all(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(breadcrumb(
                Breadcrumb::new(["Alpha", "Beta", "Gamma", "Delta", "Eps"]).max_items(None),
                s.route,
                |s: &mut S, i: usize| s.route = i,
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

    /// The painted surface fill at a crumb's rect, in device pixels. Hover
    /// tints live in the paint pass, so this reads the GPU instance.
    fn painted_fill(rt: &Runtime<S>, key: &str) -> Option<[f32; 4]> {
        let [x, y, w, h] = rect(rt, key);
        let s = 2.0; // the env's device scale
        rt.instances
            .iter()
            .find(|i| {
                (i.rect[0] - x * s).abs() < 1.5
                    && (i.rect[1] - y * s).abs() < 1.5
                    && (i.rect[2] - w * s).abs() < 1.5
                    && (i.rect[3] - h * s).abs() < 1.5
                    && i.fill[3] > 0.0
            })
            .map(|i| i.fill)
    }

    #[test]
    fn the_trail_rows_crumbs_and_separators_with_the_page_text_strong() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S { route: 2 }, view, (420.0, 120.0), env);
        rt.frame(0.0);

        let trail = info(&rt, "breadcrumb");
        assert_eq!(trail.role, "navigation", "the trail announces itself");
        assert_eq!(trail.label.as_deref(), Some("Breadcrumb"));

        // Pills and chevrons interleave left to right, pills 32 points tall.
        let mut x = 0.0;
        for i in 0..4 {
            let crumb = rect(&rt, &format!("crumb-{i}"));
            assert!(crumb[0] > x, "crumb {i} follows the previous slot");
            assert!((crumb[3] - 32.0).abs() < 0.5, "pills are min-h-8");
            x = crumb[0] + crumb[2];
            if i < 3 {
                let sep = rect(&rt, &format!("separator-{i}"));
                assert!(sep[0] > x, "the chevron follows crumb {i}");
                x = sep[0] + sep[2];
            }
        }

        let t = crate::theme::theme(false);
        for (i, expected) in PATH.iter().enumerate() {
            let crumb = info(&rt, &format!("crumb-{i}"));
            assert_eq!(crumb.label.as_deref(), Some(*expected));
            let label = info(&rt, &format!("crumb-label-{i}"));
            if i == 2 {
                assert_ne!(crumb.role, "link", "the page is not a link");
                assert_eq!(
                    label.text_color,
                    Some(t.text),
                    "the page label reads foreground"
                );
            } else {
                assert_eq!(crumb.role, "link", "ancestors are links");
                assert_eq!(
                    label.text_color,
                    Some(t.text_secondary),
                    "link labels read muted"
                );
            }
        }

        // The page hosts the shared pill and it fills the crumb edge to edge.
        assert!(
            (0..4).all(|i| pill_of(&rt, i).is_some() == (i == 2)),
            "the pill lives only on the page"
        );
        let pill = info(&rt, "page-pill-2");
        assert_eq!(
            pill.fill, t.control_track,
            "the pill wears the muted surface tint"
        );
        let crumb = rect(&rt, "crumb-2");
        assert!(
            (pill.rect[0] - crumb[0]).abs() < 0.5 && (pill.rect[2] - crumb[2]).abs() < 0.5,
            "the pill fills its crumb: {:?} vs {:?}",
            pill.rect,
            crumb
        );
    }

    #[test]
    fn navigating_flies_the_page_pill_to_the_new_crumb() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 120.0), env);
        rt.frame(0.0);

        let from = rect(&rt, "crumb-0");
        let to = rect(&rt, "crumb-2");
        assert!(
            pill_of(&rt, 0).is_some() && pill_of(&rt, 2).is_none(),
            "at rest the pill lives on crumb 0"
        );

        let (x, y) = rt.find("crumb-2").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.route, 2, "the press navigates");
        assert!(pill_of(&rt, 0).is_none(), "the old pill unmounted");

        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
        }
        let mid = pill_of(&rt, 2).expect("the re-keyed pill mounts on crumb 2");
        assert!(
            mid.rect[0] > from[0] + 1.0,
            "it left crumb 0: {} → {}",
            from[0],
            mid.rect[0]
        );

        for _ in 0..120 {
            rt.frame(1.0 / 60.0);
        }
        let done = pill_of(&rt, 2).unwrap();
        assert!(
            (done.rect[0] - to[0]).abs() < 0.5 && (done.rect[2] - to[2]).abs() < 0.5,
            "and lands filling crumb 2: {:?} vs {:?}",
            done.rect,
            to
        );
    }

    #[test]
    fn hovering_tints_a_link_while_the_page_keeps_its_pill() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S { route: 2 }, view, (420.0, 120.0), env);
        rt.frame(0.0);

        assert!(
            painted_fill(&rt, "crumb-2").is_some(),
            "the page paints its pill at rest"
        );
        assert!(
            painted_fill(&rt, "crumb-0").is_none(),
            "links paint no surface at rest"
        );

        let (x, y) = rt.find("crumb-0").unwrap();
        rt.pointer_move(x, y);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let fill = painted_fill(&rt, "crumb-0").expect("the hovered link paints the soft tint");
        // The platform hover token is a low-alpha wash (`bg-muted/60`
        // equivalent), so the settled tint is subtle by design.
        assert!(fill[3] > 0.05, "the hover wash settles in: {fill:?}");

        // Off the link, the surface goes away again; the page keeps its pill.
        rt.pointer_move(10.0, 10.0);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            painted_fill(&rt, "crumb-0").is_none(),
            "the tint clears on leave"
        );
        assert!(
            painted_fill(&rt, "crumb-2").is_some(),
            "the page pill never tints off"
        );
    }

    #[test]
    fn max_items_collapses_the_middle_into_a_static_ellipsis() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_five, (420.0, 120.0), env);
        rt.frame(0.0);

        assert!(
            mounted(&rt, "breadcrumb-ellipsis"),
            "the static ellipsis takes the collapsed middle"
        );
        for hidden in ["crumb-1", "crumb-2"] {
            assert!(!mounted(&rt, hidden), "{hidden} collapses away");
        }
        for shown in ["crumb-0", "crumb-3", "crumb-4"] {
            assert!(mounted(&rt, shown), "{shown} stays visible");
        }
        for i in 0..3 {
            assert!(mounted(&rt, &format!("separator-{i}")));
        }
        assert!(!mounted(&rt, "separator-3"), "no extra chevrons");

        let mut rt = Runtime::new(S::default(), view_all, (420.0, 120.0), env);
        rt.frame(0.0);
        assert!(
            !mounted(&rt, "breadcrumb-ellipsis"),
            "None keeps every crumb"
        );
        for i in 0..5 {
            assert!(mounted(&rt, &format!("crumb-{i}")));
        }
    }
}
