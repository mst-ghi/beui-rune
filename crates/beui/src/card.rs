//! The beUI `Card`, ported from React + Motion to a Rune element builder.
//!
//! A composable surface: the root owns the block padding and the gap, and
//! every part pads itself on the inline axis, so a part can be left out without
//! the others losing their edges — the React original's context-driven `px`
//! inset becomes an explicit [`CardSize`] argument on each part. Interactive
//! cards get their hover and press feedback from Rune's paint-only styles
//! (`hover_border`, `press_scale` on a spring), the visual equivalent of the
//! React original's hand-driven scale spring, without the card ever taking
//! focus away from the control that owns it.

use rune::tok::type_;
use rune::{Color, El, Spring, TextStyle, col, row, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Corner radius of the card (Tailwind `rounded-2xl`).
const RADIUS: f32 = 16.0;
/// Press scale of an interactive card — the React original's 0.985 squeeze.
const PRESS_SCALE: f32 = 0.985;
/// Gap between the title and its description, and between the text block and
/// the trailing action inside [`card_header`] (Tailwind `gap-1.5`).
const HEADER_GAP: f32 = 6.0;
/// Gap between the actions inside [`card_footer`] (Tailwind `gap-2`).
const FOOTER_GAP: f32 = 8.0;

/// Surface treatment of the card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardVariant {
    /// Page background with a hairline border — the default card.
    #[default]
    Outlined,
    /// Flat muted fill with no visible border — quiet secondary surfaces.
    Muted,
}

/// Spacing scale shared by the root and every part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardSize {
    /// 24 pt insets and gap — the standard card.
    #[default]
    Default,
    /// 16 pt insets and gap — dense lists and rows.
    Compact,
}

impl CardSize {
    /// (inline part inset, root block inset, root gap) in points.
    fn spacing(self) -> (f32, f32, f32) {
        match self {
            CardSize::Default => (24.0, 24.0, 24.0),
            CardSize::Compact => (16.0, 16.0, 16.0),
        }
    }
}

/// Knobs for [`card`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Card {
    variant: CardVariant,
    size: CardSize,
    interactive: bool,
    selected: bool,
    spring: Spring,
}

impl Default for Card {
    fn default() -> Self {
        Card {
            variant: CardVariant::Outlined,
            size: CardSize::Default,
            interactive: false,
            selected: false,
            spring: motion::QUICK,
        }
    }
}

impl Card {
    /// An outlined, standard-size, plain card with beUI's quick spring.
    pub fn new() -> Card {
        Card::default()
    }

    /// Sets the surface treatment.
    pub fn variant(mut self, variant: CardVariant) -> Card {
        self.variant = variant;
        self
    }

    /// Sets the spacing scale for the root and every part handed to it.
    pub fn size(mut self, size: CardSize) -> Card {
        self.size = size;
        self
    }

    /// Turns on hover and press feedback for a card that is one target as a
    /// whole. Visual only: the card never takes focus, so put the control that
    /// owns it inside; the press squeeze follows [`Card::spring`].
    pub fn interactive(mut self, interactive: bool) -> Card {
        self.interactive = interactive;
        self
    }

    /// Marks a selectable card as chosen — the accent border stands in for the
    /// React original's `border-primary` + ring. Visual only; the control
    /// inside carries the state.
    pub fn selected(mut self, selected: bool) -> Card {
        self.selected = selected;
        self
    }

    /// Overrides the hover/press spring.
    pub fn spring(mut self, spring: Spring) -> Card {
        self.spring = spring;
        self
    }
}

/// Parts for [`card_header`]: a title, an optional description under it, and
/// an optional trailing action pinned to the top right.
pub struct CardHeader {
    title: String,
    description: Option<String>,
    action: Option<El>,
}

impl CardHeader {
    /// A header with just the title.
    pub fn new(title: impl Into<String>) -> CardHeader {
        CardHeader {
            title: title.into(),
            description: None,
            action: None,
        }
    }

    /// Adds supporting text under the title.
    pub fn description(mut self, description: impl Into<String>) -> CardHeader {
        self.description = Some(description.into());
        self
    }

    /// Pins an element — a Switch, Checkbox, Badge — beside the title. Flex,
    /// not inline: an inline control would otherwise sit on a text baseline
    /// that moves when its mark appears (the React original's CardAction note).
    pub fn action(mut self, action: El) -> CardHeader {
        self.action = Some(action);
        self
    }
}

/// Renders a beUI card shell: outlined or muted surface, block padding and gap
/// from [`Card::size`]. Compose the parts onto it — [`card_header`],
/// [`card_content`], [`card_footer`] — as children, in any combination.
///
/// `on_press` fires on card presses when the card is [`Card::interactive`],
/// exactly like the props the React original spreads onto its root; a
/// visual-only card still needs the closure — pass a no-op.
///
/// ```rust,ignore
/// card(Card::new().interactive(true), |s: &mut App| s.picked = !s.picked, &t)
///     .child(card_header(CardSize::Default, CardHeader::new("Settings"), &t))
///     .child(card_content(CardSize::Default, text("Body").color(t.text)))
/// ```
pub fn card<S: 'static>(cfg: Card, on_press: impl Fn(&mut S) + 'static, t: &BeuiTheme) -> El {
    let (_, py, gap) = cfg.size.spacing();
    let (fill, border) = surface(cfg.variant, cfg.selected, t);
    let mut root = col()
        .key("card")
        .radius(RADIUS)
        .py(py)
        .gap(gap)
        .fill(fill)
        .border(1.0, border);
    if cfg.interactive {
        let hover_border = if cfg.selected {
            t.accent
        } else {
            t.card_border_strong
        };
        root = root
            .motion(cfg.spring)
            .hover_border(hover_border)
            .press_scale(PRESS_SCALE)
            .press_motion(cfg.spring, cfg.spring)
            .on_press(on_press);
    }
    root
}

/// Title and description, with an optional action pinned to the top right.
/// `size` keeps the part's inline inset in step with the root, so a header can
/// sit next to (or instead of) any other part without losing its edges.
pub fn card_header(size: CardSize, cfg: CardHeader, t: &BeuiTheme) -> El {
    let (px, _, _) = size.spacing();
    let mut text_col = col()
        .key("card-header-text")
        .grow(1.0)
        .gap(HEADER_GAP)
        .child(text(cfg.title).font(title_style()).color(t.text));
    if let Some(description) = cfg.description {
        text_col = text_col.child(
            text(description)
                .font(description_style())
                .color(t.text_secondary)
                .wrap(),
        );
    }
    let mut header = row().key("card-header").px(px).gap(HEADER_GAP);
    header = header.child(text_col);
    if let Some(action) = cfg.action {
        // self-start, like the React original's CardAction: the action hugs
        // its own height at the top of the header instead of stretching.
        header = header.child(action.self_start());
    }
    header
}

/// Body slot: pads its content on the inline axis so it lines up with the
/// header and footer whatever the root's [`CardSize`] is. Style the body's
/// text yourself — `text("…").color(t.text)` — the way every other beui part
/// takes explicit theme colors.
pub fn card_content(size: CardSize, body: El) -> El {
    let (px, _, _) = size.spacing();
    col().key("card-content").px(px).child(body)
}

/// Row of actions at the bottom of the card, padded on the inline axis.
pub fn card_footer(size: CardSize, children: impl IntoIterator<Item = El>) -> El {
    let (px, _, _) = size.spacing();
    let mut footer = row().key("card-footer").px(px).gap(FOOTER_GAP).center_y();
    for child in children {
        footer = footer.child(child);
    }
    footer
}

/// Title typography: Tailwind `text-base font-medium` (16/500, snug).
fn title_style() -> TextStyle {
    TextStyle {
        size: 16.0,
        weight: 500.0,
        line_height: 20.0,
        tracking: 0.0,
        ..type_::BODY
    }
}

/// Description typography: Tailwind `text-sm` (14/400, relaxed).
fn description_style() -> TextStyle {
    TextStyle {
        size: 14.0,
        weight: 400.0,
        line_height: 20.0,
        tracking: 0.0,
        ..type_::BODY
    }
}

/// Resolves (fill, border) for the variant; a selected card swaps the border
/// for the accent, whatever the surface.
fn surface(variant: CardVariant, selected: bool, t: &BeuiTheme) -> (Color, Color) {
    let (fill, border) = match variant {
        CardVariant::Outlined => (t.bg, t.card_border),
        CardVariant::Muted => (t.control_track, Color::TRANSPARENT),
    };
    (fill, if selected { t.accent } else { border })
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col, el};

    use super::*;

    #[derive(Default)]
    struct S {
        picks: u32,
    }

    /// One default card with header + content + footer, centered on the page.
    /// Like the React original's block element, the card takes its width from
    /// its parent — here an explicit 320 pt, the way a caller would bound it.
    fn view(_s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col().w_full().h_full().center().fill(t.bg).child(
            card(Card::new(), |_: &mut S| {}, &t)
                .w(320.0)
                .child(card_header(
                    CardSize::Default,
                    CardHeader::new("Launch checklist")
                        .description("Every spring rides the GPU.")
                        .action(
                            el().key("card-action")
                                .size(20.0, 20.0)
                                .radius(10.0)
                                .fill(t.accent),
                        ),
                    &t,
                ))
                .child(card_content(
                    CardSize::Default,
                    text("Nose cone: attached.").color(t.text),
                ))
                .child(card_footer(
                    CardSize::Default,
                    [text("T-minus 10").color(t.text_secondary)],
                )),
        )
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        rt.presented(key).unwrap().0
    }

    #[test]
    fn the_root_owns_the_block_padding_and_parts_pad_the_inline_axis() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 400.0), env);
        rt.frame(0.0);

        // Root: 24 pt block padding (the hairline border paints inside the
        // padding box, so the inset reports padding only); no inline padding.
        assert_eq!(info(&rt, "card").inset, [0.0, 24.0, 0.0, 24.0]);
        // Parts: 24 pt inline padding of their own, nothing on the block axis.
        assert_eq!(info(&rt, "card-header").inset, [24.0, 0.0, 24.0, 0.0]);
        assert_eq!(info(&rt, "card-content").inset, [24.0, 0.0, 24.0, 0.0]);
        assert_eq!(info(&rt, "card-footer").inset, [24.0, 0.0, 24.0, 0.0]);

        // The gap between consecutive parts is the root's own 24 pt.
        let header_bottom = rect(&rt, "card-header")[1] + rect(&rt, "card-header")[3];
        let content_top = rect(&rt, "card-content")[1];
        assert!(
            (content_top - header_bottom - 24.0).abs() < 0.5,
            "root gap separates header → content: {header_bottom} → {content_top}"
        );
        let content_bottom = rect(&rt, "card-content")[1] + rect(&rt, "card-content")[3];
        let footer_top = rect(&rt, "card-footer")[1];
        assert!(
            (footer_top - content_bottom - 24.0).abs() < 0.5,
            "and content → footer: {content_bottom} → {footer_top}"
        );

        // The action fills the leftover space's far edge (grid `[1fr auto]`):
        // flush with the header's right inset, pinned to the top.
        let header = rect(&rt, "card-header");
        let action = rect(&rt, "card-action");
        let action_right = action[0] + action[2];
        assert!(
            (action_right - (header[0] + header[2] - 24.0)).abs() < 0.5,
            "action pins to the header's right inset: {action_right} vs {}",
            header[0] + header[2] - 24.0
        );
        assert!(
            (action[1] - header[1]).abs() < 0.5,
            "and sits at the top of the header: {} vs {}",
            action[1],
            header[1]
        );
    }

    #[test]
    fn compact_cards_tighten_every_inset() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let view_compact = move |_: &S, _: &mut Cx<S>| {
            let t = crate::theme::theme(false);
            col().w_full().h_full().center().fill(t.bg).child(
                card(Card::new().size(CardSize::Compact), |_: &mut S| {}, &t)
                    .w(280.0)
                    .child(card_header(
                        CardSize::Compact,
                        CardHeader::new("Compact"),
                        &t,
                    )),
            )
        };
        let view_compact: fn(&S, &mut Cx<S>) -> El = view_compact;
        let mut rt = Runtime::new(S::default(), view_compact, (420.0, 300.0), env);
        rt.frame(0.0);

        assert_eq!(info(&rt, "card").inset, [0.0, 16.0, 0.0, 16.0]);
        assert_eq!(info(&rt, "card-header").inset, [16.0, 0.0, 16.0, 0.0]);
    }

    #[test]
    fn an_interactive_card_squashes_on_press_and_springs_back() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let view_interactive = move |_s: &S, _: &mut Cx<S>| {
            let t = crate::theme::theme(false);
            col().w_full().h_full().center().fill(t.bg).child(
                card(Card::new().interactive(true), |s: &mut S| s.picks += 1, &t)
                    .w(320.0)
                    .child(card_header(
                        CardSize::Default,
                        CardHeader::new("Press me"),
                        &t,
                    )),
            )
        };
        let view_interactive: fn(&S, &mut Cx<S>) -> El = view_interactive;
        let mut rt = Runtime::new(S::default(), view_interactive, (420.0, 300.0), env);
        rt.frame(0.0);

        let scale = |rt: &Runtime<S>| info(rt, "card").scale;
        assert!(
            (scale(&rt) - 1.0).abs() < 0.01,
            "at rest the card is unscaled"
        );

        let (x, y) = rt.find("card").unwrap();
        rt.pointer_down(x, y);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        let mid = scale(&rt);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let squeezed = scale(&rt);
        assert!(
            mid > PRESS_SCALE && mid < 1.0,
            "the squeeze travels toward {PRESS_SCALE}: {mid}"
        );
        assert!(
            (squeezed - PRESS_SCALE).abs() < 0.02,
            "and lands at {PRESS_SCALE}, got {squeezed}"
        );

        rt.pointer_up(x, y);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert!((scale(&rt) - 1.0).abs() < 0.02, "release springs back");
        assert_eq!(rt.state.picks, 1, "one card press, one pick");
    }

    #[test]
    fn surfaces_follow_the_variant_and_selection() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let t = crate::theme::theme(false);

        let cases: [(&str, fn(&S, &mut Cx<S>) -> El, Color, Option<Color>); 4] = [
            ("outlined", view_outlined, t.bg, Some(t.card_border)),
            (
                "muted",
                view_muted,
                t.control_track,
                Some(Color::TRANSPARENT),
            ),
            ("selected", view_selected, t.bg, Some(t.accent)),
            (
                "muted-selected",
                view_muted_selected,
                t.control_track,
                Some(t.accent),
            ),
        ];
        for (name, view_case, fill, border) in cases {
            let mut rt = Runtime::new(S::default(), view_case, (420.0, 300.0), env);
            rt.frame(0.0);
            let c = info(&rt, "card");
            assert_eq!(c.fill, fill, "{name} fill");
            assert_eq!(c.border_color, border, "{name} border");
        }
    }

    fn card_surface_view(cfg: Card, _s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(card(cfg, |_: &mut S| {}, &t).w(280.0))
    }

    fn view_outlined(s: &S, cx: &mut Cx<S>) -> El {
        card_surface_view(Card::new(), s, cx)
    }

    fn view_muted(s: &S, cx: &mut Cx<S>) -> El {
        card_surface_view(Card::new().variant(CardVariant::Muted), s, cx)
    }

    fn view_selected(s: &S, cx: &mut Cx<S>) -> El {
        card_surface_view(Card::new().selected(true), s, cx)
    }

    fn view_muted_selected(s: &S, cx: &mut Cx<S>) -> El {
        card_surface_view(
            Card::new().variant(CardVariant::Muted).selected(true),
            s,
            cx,
        )
    }

    #[test]
    fn hover_lights_only_the_interactive_card() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let view_interactive = move |_: &S, _: &mut Cx<S>| {
            let t = crate::theme::theme(false);
            col().w_full().h_full().center().fill(t.bg).child(
                card(Card::new().interactive(true), |_: &mut S| {}, &t)
                    .w(320.0)
                    .child(card_header(
                        CardSize::Default,
                        CardHeader::new("Hover me"),
                        &t,
                    )),
            )
        };
        let view_interactive: fn(&S, &mut Cx<S>) -> El = view_interactive;
        let mut rt = Runtime::new(S::default(), view_interactive, (420.0, 300.0), env);
        rt.frame(0.0);
        // Land on the card's own top padding band — a direct hit on the root,
        // not on the header child inside it.
        let [x, y, w, _] = rect(&rt, "card");
        rt.pointer_move(x + w / 2.0, y + 12.0);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            info(&rt, "card").hover > 0.9,
            "the interactive card lights its hover"
        );

        let view_plain = move |_: &S, _: &mut Cx<S>| {
            let t = crate::theme::theme(false);
            col().w_full().h_full().center().fill(t.bg).child(
                card(Card::new(), |_: &mut S| {}, &t)
                    .w(320.0)
                    .child(card_header(CardSize::Default, CardHeader::new("Plain"), &t)),
            )
        };
        let view_plain: fn(&S, &mut Cx<S>) -> El = view_plain;
        let mut rt = Runtime::new(S::default(), view_plain, (420.0, 300.0), env);
        rt.frame(0.0);
        let [x, y, w, _] = rect(&rt, "card");
        rt.pointer_move(x + w / 2.0, y + 12.0);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            info(&rt, "card").hover < 0.01,
            "a plain card never lights its hover"
        );
    }
}
