//! The beUI `Card`, ported from React + Motion to a Rune element builder.
//!
//! beUI's card is a rounded shell its parts pad themselves into: the root owns
//! the block padding and the gap, each part owns its inline padding, so a part
//! can be left out without the others losing their edges. An `interactive`
//! card is one press target — the border deepens on hover and the whole
//! surface dips to 0.985 on beUI's spring — and a `selected` card wears the
//! accent as its border plus a 1 pt ring outside it.

use rune::tok::type_;
use rune::{El, Shadow, Spring, TextStyle, col, row, text};

use crate::motion;
use crate::theme::BeuiTheme;

/// Visual weight of the shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardVariant {
    /// Page fill with a hairline border — the default surface.
    #[default]
    Outlined,
    /// Muted fill with no border — a quiet, inset surface.
    Muted,
}

/// Spacing scale shared by the root and every part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardSize {
    #[default]
    Default,
    Compact,
}

impl CardSize {
    /// Root block padding and gap (`py-6 gap-6` / `py-4 gap-4`).
    fn block(self) -> f32 {
        match self {
            Self::Default => 24.0,
            Self::Compact => 16.0,
        }
    }

    /// Part inline padding (`px-6` / `px-4`).
    fn inset(self) -> f32 {
        match self {
            Self::Default => 24.0,
            Self::Compact => 16.0,
        }
    }
}

/// Corner radius (`rounded-2xl`).
const RADIUS: f32 = 16.0;

/// How far an interactive card dips while pressed, matching beUI's
/// `animate(scale, 0.985, SPRING_PRESS)`.
const PRESS_SCALE: f32 = 0.985;

/// Knobs for [`card`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Card {
    variant: CardVariant,
    size: CardSize,
    interactive: bool,
    selected: bool,
    width: Option<f32>,
    spring: Spring,
}

impl Default for Card {
    fn default() -> Self {
        Card {
            variant: CardVariant::Outlined,
            size: CardSize::Default,
            interactive: false,
            selected: false,
            width: None,
            spring: motion::SPRINGY,
        }
    }
}

impl Card {
    /// An outlined, default-size, static card with beUI's default spring.
    pub fn new() -> Card {
        Card::default()
    }

    /// Sets the visual weight.
    pub fn variant(mut self, variant: CardVariant) -> Card {
        self.variant = variant;
        self
    }

    /// Sets the root's spacing scale; give each part the same [`CardSize`]
    /// via its own `size` knob.
    pub fn size(mut self, size: CardSize) -> Card {
        self.size = size;
        self
    }

    /// Hover border and press dip. The press needs press ownership: attach
    /// `.on_press(...)` to the returned element, exactly like a button.
    pub fn interactive(mut self, interactive: bool) -> Card {
        self.interactive = interactive;
        self
    }

    /// Marks a selectable card as chosen — the accent becomes the border and a
    /// 1 pt ring outside it. Visual only; the control inside carries the state.
    pub fn selected(mut self, selected: bool) -> Card {
        self.selected = selected;
        self
    }

    /// Fixes the width; unset, the card fills its parent.
    pub fn width(mut self, width: f32) -> Card {
        self.width = Some(width);
        self
    }

    /// Overrides the layout spring (it also drives the ring's colour spring).
    pub fn spring(mut self, spring: Spring) -> Card {
        self.spring = spring;
        self
    }
}

/// Renders a beUI card shell. Stack the parts — [`card_header`],
/// [`card_content`], [`card_footer`] — as its children, and give each part the
/// card's [`CardSize`] so the insets agree:
///
/// ```rust,ignore
/// card(Card::new().width(280.0).size(CardSize::Compact), &t)
///     .child(card_header(
///         CardHeader::new("Team plan")
///             .description("Everything in Free, plus unlimited seats.")
///             .action(badge(Badge::new("Beta"), &t))
///             .size(CardSize::Compact),
///         &t,
///     ))
///     .child(card_content(CardContent::new().size(CardSize::Compact)).child(...))
///     .child(card_footer(CardFooter::new().size(CardSize::Compact)).child(...))
/// ```
///
/// An interactive card never takes focus itself; attach `.on_press(...)` to
/// the returned element to make the whole card one press target and the press
/// dip and hover border come alive.
pub fn card(cfg: Card, t: &BeuiTheme) -> El {
    let mut root = col()
        .key("card")
        .gap(cfg.size.block())
        .py(cfg.size.block())
        .radius(RADIUS)
        .fill(match cfg.variant {
            CardVariant::Outlined => t.bg,
            CardVariant::Muted => t.control_track,
        })
        .motion(cfg.spring);
    if let Some(w) = cfg.width {
        root = root.w(w);
    }
    if cfg.selected {
        // `border-primary` plus `shadow-[0_0_0_1px_var(--primary)]`: Rune
        // draws a zero-blur, zero-offset shadow with a spread as a ring
        // outside the border box, so the ring rides the same spring.
        root = root
            .border(1.0, t.accent)
            .box_shadow(Shadow {
                spread: 1.0,
                color: t.accent,
                ..Shadow::default()
            })
            .hover_border(t.accent);
    } else {
        if cfg.variant == CardVariant::Outlined {
            root = root.border(1.0, t.card_border);
        }
        if cfg.interactive {
            root = root.hover_border(t.separator);
        }
    }
    if cfg.interactive {
        root = root
            .press_scale(PRESS_SCALE)
            .press_motion(cfg.spring, cfg.spring);
    }
    root
}

/// Knobs for [`card_header`]: the title block plus an optional trailing action.
#[derive(Clone)]
pub struct CardHeader {
    size: CardSize,
    title: String,
    description: Option<String>,
    action: Option<El>,
}

impl CardHeader {
    /// A header carrying the given title.
    pub fn new(title: impl Into<String>) -> CardHeader {
        CardHeader {
            size: CardSize::default(),
            title: title.into(),
            description: None,
            action: None,
        }
    }

    /// Adds the secondary line under the title.
    pub fn description(mut self, description: impl Into<String>) -> CardHeader {
        self.description = Some(description.into());
        self
    }

    /// Pins a control — a badge, a switch — to the top right, beside the
    /// title and description.
    pub fn action(mut self, action: El) -> CardHeader {
        self.action = Some(action);
        self
    }

    /// Sets the inline padding scale.
    pub fn size(mut self, size: CardSize) -> CardHeader {
        self.size = size;
        self
    }
}

/// Renders a beUI card header: the title (and optional description) taking
/// the card's free width, with the optional action pinned to the top right —
/// beUI's grid collapsed into one row.
pub fn card_header(cfg: CardHeader, t: &BeuiTheme) -> El {
    let mut block = col()
        .key("card-title-block")
        .gap(6.0)
        .grow(1.0)
        .child(card_title(cfg.title, t));
    if let Some(description) = cfg.description {
        block = block.child(card_description(description, t));
    }
    let mut header = row()
        .key("card-header")
        .items_start()
        .px(cfg.size.inset())
        .child(block);
    if let Some(action) = cfg.action {
        header = header.child(action);
    }
    header
}

/// Renders a beUI card title — the medium-weight 16 pt heading line.
pub fn card_title(title: impl Into<String>, t: &BeuiTheme) -> El {
    text(title.into())
        .key("card-title")
        .font(TextStyle {
            size: 16.0,
            weight: 500.0,
            line_height: 22.0,
            tracking: 0.0,
            ..type_::BODY
        })
        .color(t.text)
}

/// Renders a beUI card description — the relaxed secondary line under a
/// [`card_title`].
pub fn card_description(description: impl Into<String>, t: &BeuiTheme) -> El {
    text(description.into())
        .key("card-description")
        .font(TextStyle {
            size: 14.0,
            weight: 400.0,
            line_height: 22.0,
            tracking: 0.0,
            ..type_::BODY
        })
        .color(t.text_secondary)
}

/// Knobs for [`card_content`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardContent {
    /// Inline padding scale; matches the card's own [`CardSize`].
    pub size: CardSize,
}

impl CardContent {
    /// A default-size content block.
    pub fn new() -> CardContent {
        CardContent::default()
    }

    /// Sets the inline padding scale.
    pub fn size(mut self, size: CardSize) -> CardContent {
        self.size = size;
        self
    }
}

/// Renders a beUI card content block: a plain column padded on the inline
/// axis. Style its text yourself — [`card_description`]'s 14 pt is a good fit.
pub fn card_content(cfg: CardContent) -> El {
    col().key("card-content").px(cfg.size.inset())
}

/// Knobs for [`card_footer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardFooter {
    /// Inline padding scale; matches the card's own [`CardSize`].
    pub size: CardSize,
}

impl CardFooter {
    /// A default-size footer row.
    pub fn new() -> CardFooter {
        CardFooter::default()
    }

    /// Sets the inline padding scale.
    pub fn size(mut self, size: CardSize) -> CardFooter {
        self.size = size;
        self
    }
}

/// Renders a beUI card footer: a row for actions, one small gap wide.
pub fn card_footer(cfg: CardFooter) -> El {
    row()
        .key("card-footer")
        .gap(8.0)
        .px(cfg.size.inset())
        .center_y()
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        picked: bool,
        clicks: u32,
    }

    /// One static outlined card with the three canonical parts.
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(
                card(Card::new().width(260.0), &t)
                    .child(card_header(
                        CardHeader::new("Team plan").description("Everything in Free, plus seats."),
                        &t,
                    ))
                    .child(
                        card_content(CardContent::new())
                            .child(text("5 seats included.").color(t.text_secondary)),
                    )
                    .child(card_footer(CardFooter::new())),
            )
            .child(text(if s.picked { "picked" } else { "plain" }))
    }

    /// One interactive, selectable card — the press/hover/ring scenarios.
    fn view_pick(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col().w_full().h_full().center().fill(t.bg).child(
            card(
                Card::new()
                    .interactive(true)
                    .selected(s.picked)
                    .width(240.0),
                &t,
            )
            .on_press(|s: &mut S| {
                s.clicks += 1;
                s.picked = !s.picked;
            })
            .child(card_header(CardHeader::new("Pick me"), &t)),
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

    /// The painted border colour of the shell's instance, in device pixels.
    /// Hover overrides live in the paint pass — `ElementInfo` keeps the
    /// authored border — so this reads the GPU instance instead.
    fn painted_border(rt: &Runtime<S>) -> [f32; 4] {
        let [x, y, w, h] = rect(rt, "card");
        let s = 2.0; // the env's device scale
        rt.instances
            .iter()
            .find(|i| {
                (i.rect[0] - x * s).abs() < 1.5
                    && (i.rect[1] - y * s).abs() < 1.5
                    && (i.rect[2] - w * s).abs() < 1.5
                    && (i.rect[3] - h * s).abs() < 1.5
                    && i.border[3] > 0.0
            })
            .map(|i| i.border)
            .unwrap_or_else(|| panic!("the card paints a bordered instance"))
    }

    #[test]
    fn the_parts_own_the_inline_padding_and_the_root_the_block() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 420.0), env);
        rt.frame(0.0);

        let header = info(&rt, "card-header");
        assert!(
            (header.inset[0] - 24.0).abs() < 0.5 && (header.inset[2] - 24.0).abs() < 0.5,
            "the header pads itself px-6: {:?}",
            header.inset
        );
        let (root_y, header_y) = (rect(&rt, "card")[1], rect(&rt, "card-header")[1]);
        assert!(
            (header_y - root_y - 24.0).abs() < 0.5,
            "the root pads the block py-6: {root_y} → {header_y}"
        );

        let title = info(&rt, "card-title");
        let style = title.text_style.expect("the title carries its style");
        assert!(
            (style.size - 16.0).abs() < 0.1 && (style.weight - 500.0).abs() < 0.1,
            "the title is the 16 pt medium line: {:?}",
            style.size
        );
        let description = info(&rt, "card-description");
        let style = description
            .text_style
            .expect("the description carries its style");
        assert!(
            (style.size - 14.0).abs() < 0.1,
            "the description is the 14 pt line: {:?}",
            style.size
        );

        // Parts the card can live without: drop the content block and the
        // footer still pads itself the same way.
        let footer = info(&rt, "card-footer");
        assert!(
            (footer.inset[0] - 24.0).abs() < 0.5,
            "the footer pads itself too: {:?}",
            footer.inset
        );
    }

    #[test]
    fn the_muted_variant_drops_the_border_and_insets_tighter() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let view_muted = |_: &S, _: &mut Cx<S>| {
            let t = crate::theme::theme(false);
            col().w_full().h_full().center().fill(t.bg).child(
                card(
                    Card::new()
                        .variant(CardVariant::Muted)
                        .size(CardSize::Compact)
                        .width(240.0),
                    &t,
                )
                .child(card_header(
                    CardHeader::new("Quiet").size(CardSize::Compact),
                    &t,
                )),
            )
        };
        let view_muted: fn(&S, &mut Cx<S>) -> El = view_muted;
        let mut rt = Runtime::new(S::default(), view_muted, (420.0, 240.0), env);
        rt.frame(0.0);

        let shell = info(&rt, "card");
        assert_eq!(shell.border_color, None, "muted cards wear no border");
        assert_eq!(
            shell.fill,
            crate::theme::theme(false).control_track,
            "the muted fill is the quiet track colour"
        );
        let (root_y, header_y) = (rect(&rt, "card")[1], rect(&rt, "card-header")[1]);
        assert!(
            (header_y - root_y - 16.0).abs() < 0.5,
            "compact cards pad the block py-4: {root_y} → {header_y}"
        );
        let header = info(&rt, "card-header");
        assert!(
            (header.inset[0] - 16.0).abs() < 0.5,
            "compact parts inset px-4: {:?}",
            header.inset
        );
    }

    #[test]
    fn pressing_dips_the_card_on_the_spring_and_selecting_rings_it() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_pick, (420.0, 240.0), env);
        rt.frame(0.0);

        let scale = |rt: &Runtime<S>| info(rt, "card").scale;
        assert!(
            (scale(&rt) - 1.0).abs() < 0.01,
            "at rest the card is unscaled"
        );

        // Hover first, on the untouched card: the hairline repaints in the
        // stronger line.
        let plain = painted_border(&rt);
        let (cx, cy) = rt.find("card").unwrap();
        rt.pointer_move(cx, cy);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let hovered = painted_border(&rt);
        assert_ne!(plain, hovered, "hover repaints the border");

        // Press on the shell's own padding, away from any child control.
        let [x, y, _, _] = rect(&rt, "card");
        rt.pointer_down(x + 10.0, y + 10.0);
        rt.frame(1.0 / 60.0);
        let mid = scale(&rt);
        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
        }
        let dipped = scale(&rt);
        assert!(mid > PRESS_SCALE && mid < 1.0, "the dip travels: {mid}");
        assert!(
            (dipped - PRESS_SCALE).abs() < 0.01,
            "and lands at {PRESS_SCALE}, got {dipped}"
        );

        rt.pointer_up(x + 10.0, y + 10.0);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert!((scale(&rt) - 1.0).abs() < 0.02, "the dip springs back");
        assert_eq!(rt.state.clicks, 1, "one press, one click");

        // That press also selected the card: the accent becomes the border,
        // with the ring riding the same spring.
        let t = crate::theme::theme(false);
        assert!(rt.state.picked, "the press toggled the selection");
        assert_eq!(
            info(&rt, "card").border_color,
            Some(t.accent),
            "selected, the border is the accent"
        );

        // Press again to deselect: back to the plain hairline.
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.clicks, 2, "and the second press still counts");
        assert!(!rt.state.picked, "back to the plain card");
    }
}
