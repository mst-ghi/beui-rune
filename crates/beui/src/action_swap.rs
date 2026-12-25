//! The beUI `Action Swap` family (beui.dev's motion/action-swap: the blur,
//! cascade and roll variants of one core), ported from React + Motion to Rune
//! element builders.
//!
//! beUI ships one component in three animations: a pill button that steps
//! through a list of items on press — each press swaps the label (and icon)
//! to the next item while the old one leaves — with the button's own width
//! gliding as the label length changes. The three variants share one core:
//! **blur** (the label re-lands from 0.9 scale under a 2 px blur on beUI's
//! `SPRING_SWAP` spring, the outgoing layer blurs out to 0.96 over a 0.16 s
//! ease-out), **roll** (the label rolls in from 90 % below under a 3 px blur
//! and out through the top, exit 0.14 s) and **cascade** (the label rolls one
//! letter at a time, left to right, staggered 0.025 s per position, exits at
//! half the stagger). The icon swaps with the same two single-element
//! variants (blur lands from 0.25 scale; roll travels ±12 pt); cascade maps
//! to roll for icons.
//!
//! Rune maps every lane one-to-one, and two of the three variants are already
//! proven in this collection: the blur swap is the theme toggle's icon swap
//! verbatim (keyed layer, insertion transition on [`SPRING_SWAP`], child exit
//! over 0.16 s), and the cascade is the text cascade's letter roll (letters
//! keyed by position, `enter_delay(position × 0.025)`, exits at half the
//! stagger, ±105 % of the line on the swap spring under a 3 px blur). The
//! roll adds [`El::offset`] lanes at 90 % of the line height. beUI's
//! invisible sizer span (which keeps the slot wide for the incoming label)
//! becomes an opacity-0 text of the active label, and beUI's
//! `clipPath: inset(0 -999px)` (clip the line vertically, extend
//! horizontally) becomes [`El::clip_y`] on the text slot. The button shell
//! maps the variant fills and sizes onto the theme, the press squashes to
//! beUI's 0.97 via [`El::press_scale`] on [`SPRING_PRESS`], and the width
//! glide rides [`El::motion`] on beUI's `SPRING_LAYOUT` — beUI animates
//! press and layout with two springs and Rune folds them the same way the
//! theme toggle folded its page repaint: one mechanism, same read.
//!
//! Deferred with notes: `ariaLabel` per item (the label text is the
//! accessible name, as beUI's fallback does), the ghost variant's
//! `hover:text-foreground` (Rune has no hover-text lane — the hover wash
//! carries the hover), and beUI's `layout="position"` spans (Rune's flex
//! children never stretch to the gliding width in the first place). Reduce
//! Motion lands the swap at once, which is beUI's `useReducedMotion` branch
//! natively.

use rune::{Color, Curve, Easing, El, TextStyle, Transition, el, row, text};

use crate::motion::{SPRING_LAYOUT, SPRING_PRESS, SPRING_SWAP};
use crate::theme::BeuiTheme;

/// How the label and icon swap between items (beUI's `animation` prop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwapAnimation {
    /// Re-lands from 0.9 scale under a 2 px blur (default).
    #[default]
    Blur,
    /// Rolls in from 90 % below and out through the top under a 3 px blur.
    Roll,
    /// Rolls one letter at a time, left to right, 0.025 s per position.
    Cascade,
}

/// Visual weight of the pill (beUI's `variant` prop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwapVariant {
    /// Accent fill — the main action.
    #[default]
    Primary,
    /// Card fill with a border — secondary actions.
    Secondary,
    /// Transparent with a border — inline actions.
    Outline,
    /// Text-only with a hover wash.
    Ghost,
}

/// Physical size of the pill (beUI's `size` prop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwapSize {
    /// 32 pt tall, 12 px text.
    Small,
    /// 40 pt tall, 14 px text (default).
    #[default]
    Medium,
    /// 48 pt tall, 16 px text.
    Large,
    /// A 40 × 40 circle showing only the icon (beUI's `size: "icon"`).
    Icon,
}

impl SwapSize {
    /// (height, horizontal padding, slot gap, label font) per size — beUI's
    /// `SIZE_CLASS` (`h-8 px-3 text-xs` / `h-10 px-4 text-sm` /
    /// `h-12 px-5 text-base` at font-medium).
    fn dims(self) -> (f32, f32, f32, TextStyle) {
        match self {
            SwapSize::Small => (32.0, 12.0, 6.0, TextStyle::new(12.0, 500.0).lh(15.0)),
            SwapSize::Medium => (40.0, 16.0, 8.0, TextStyle::new(14.0, 500.0).lh(17.5)),
            SwapSize::Large => (48.0, 20.0, 10.0, TextStyle::new(16.0, 500.0).lh(20.0)),
            // The icon size is a 40 × 40 circle: same height as medium, no
            // horizontal padding (the icon slot centres itself).
            SwapSize::Icon => (40.0, 0.0, 0.0, TextStyle::new(14.0, 500.0).lh(17.5)),
        }
    }
}

/// One state the button steps through (beUI's `ActionSwapItem`).
#[derive(Clone)]
pub struct SwapItem {
    /// Unique key, used as the button's value.
    pub id: String,
    /// Text shown on the button while this item is active.
    pub label: String,
    /// Icon shown before the label while this item is active (a caller-built
    /// 16 × 16 el, or `None`).
    pub icon: Option<El>,
}

impl SwapItem {
    /// A text-only item.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> SwapItem {
        SwapItem {
            id: id.into(),
            label: label.into(),
            icon: None,
        }
    }

    /// Attaches the item's icon (a caller-built 16 × 16 el).
    pub fn icon(mut self, icon: El) -> SwapItem {
        self.icon = Some(icon);
        self
    }
}

/// Knobs for [`action_swap`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct ActionSwap {
    key: String,
    items: Vec<SwapItem>,
    value: usize,
    animation: SwapAnimation,
    variant: SwapVariant,
    size: SwapSize,
    cycle: bool,
    disabled: bool,
    icon_only: bool,
}

impl ActionSwap {
    /// A primary, medium, blur-swap button stepping through `items` from the
    /// first one.
    pub fn new(items: impl IntoIterator<Item = SwapItem>) -> ActionSwap {
        ActionSwap {
            key: "action-swap".into(),
            items: items.into_iter().collect(),
            value: 0,
            animation: SwapAnimation::Blur,
            variant: SwapVariant::Primary,
            size: SwapSize::Medium,
            cycle: true,
            disabled: false,
            icon_only: false,
        }
    }

    /// The reveal's element key.
    pub fn key(mut self, key: impl Into<String>) -> ActionSwap {
        self.key = key.into();
        self
    }

    /// The index of the shown item (the caller owns the value).
    pub fn value(mut self, index: usize) -> ActionSwap {
        self.value = index;
        self
    }

    /// How the label and icon swap. Default: [`SwapAnimation::Blur`].
    pub fn animation(mut self, animation: SwapAnimation) -> ActionSwap {
        self.animation = animation;
        self
    }

    /// Visual weight of the pill. Default: [`SwapVariant::Primary`].
    pub fn variant(mut self, variant: SwapVariant) -> ActionSwap {
        self.variant = variant;
        self
    }

    /// Physical size of the pill. Default: [`SwapSize::Medium`].
    pub fn size(mut self, size: SwapSize) -> ActionSwap {
        self.size = size;
        self.icon_only = self.icon_only || matches!(size, SwapSize::Icon);
        self
    }

    /// Wraps to the first item after the last (beUI's `cycle`, default
    /// true). Without it the press stops advancing at the end.
    pub fn cycle(mut self, yes: bool) -> ActionSwap {
        self.cycle = yes;
        self
    }

    /// Disables interaction and mutes the fill.
    pub fn disabled(mut self, yes: bool) -> ActionSwap {
        self.disabled = yes;
        self
    }

    /// Shows only the icon; the label becomes the accessible name (beUI's
    /// `iconOnly`).
    pub fn icon_only(mut self, yes: bool) -> ActionSwap {
        self.icon_only = yes;
        self
    }
}

// beUI's swap constants, kept verbatim.
/// A light blur that softens the crossing without smearing small glyphs
/// (beUI's `SWAP_BLUR`).
const SWAP_BLUR: f32 = 2.0;
/// The roll's deeper blur (beUI's `ROLL_BLUR`).
const ROLL_BLUR: f32 = 3.0;
/// Cascade rolls the label one letter at a time, 0.025 s per position
/// (beUI's `CASCADE_STAGGER`).
const CASCADE_STAGGER: f32 = 0.025;
/// The roll travels 90 % of the label's own height (beUI's `y: "90%"`).
const ROLL_TRAVEL: f32 = 0.9;
/// The cascade travels 105 % of the line (beUI's `y: "105%"`).
const CASCADE_TRAVEL: f32 = 1.05;
/// The icon roll travels 12 pt (beUI's roll icon `y: 12`).
const ICON_ROLL: f32 = 12.0;
/// The blur icon lands from 0.25 scale (beUI's icon blur `initial.scale`).
const ICON_BLUR_SCALE: f32 = 0.25;
/// The icon slot is 16 pt (beUI's `h-4 w-4`).
const ICON_SLOT: f32 = 16.0;
/// The outgoing blur layer leaves over 0.16 s ease-out (beUI's
/// `BLUR_EXIT_TRANSITION`).
const BLUR_EXIT: Curve = Curve::Tween {
    duration: 0.16,
    easing: Easing::EASE_OUT,
};
/// The outgoing roll layer leaves over 0.14 s ease-out (beUI's
/// `ROLL_EXIT_TRANSITION`).
const ROLL_EXIT: Curve = Curve::Tween {
    duration: 0.14,
    easing: Easing::EASE_OUT,
};

/// Renders a beUI action swap. `on_change` is called with the next item's
/// index on press; the caller owns the value and passes it back through
/// [`ActionSwap::value`], exactly like beUI's controlled `value` /
/// `onValueChange` pair.
///
/// ```rust,ignore
/// action_swap(
///     ActionSwap::new(vec![
///         SwapItem::new("play", "Play"),
///         SwapItem::new("pause", "Pause"),
///     ])
///     .value(s.value)
///     .animation(SwapAnimation::Roll),
///     |s: &mut App, next| s.value = next,
///     &t,
/// )
/// ```
pub fn action_swap<S: 'static>(
    cfg: ActionSwap,
    on_change: impl Fn(&mut S, usize) + 'static,
    t: &BeuiTheme,
) -> El {
    let ActionSwap {
        key,
        items,
        value,
        animation,
        variant,
        size,
        cycle,
        disabled,
        icon_only,
    } = cfg;
    let (h, px, gap, font) = size.dims();
    let icon_size = match size {
        SwapSize::Small => 16.0,
        _ => ICON_SLOT,
    };
    let line = font.line_px();

    let active = items.get(value.min(items.len().saturating_sub(1)));
    let Some(active) = active else {
        return el();
    };
    let has_icon = items.iter().any(|i| i.icon.is_some());
    let next_index = if cycle && !items.is_empty() {
        Some((value + 1) % items.len())
    } else {
        None
    };
    let on_change = std::rc::Rc::new(on_change);

    // The variant fills (beUI's VARIANT_CLASS on the theme tokens).
    let (fill, border, label_color, hover_fill) = match variant {
        SwapVariant::Primary => (t.accent, None, t.on_accent, Some(t.accent_hover)),
        // beUI's secondary hover re-states the base border: no visible hover.
        SwapVariant::Secondary => (t.card, Some(t.card_border), t.text, None),
        SwapVariant::Outline => (Color::srgba(0), Some(t.card_border), t.text, Some(t.hover)),
        // beUI's ghost hover also lightens the text; Rune has no hover-text
        // lane, so the wash carries the hover.
        SwapVariant::Ghost => (Color::srgba(0), None, t.text_secondary, Some(t.hover)),
    };
    let disabled_colors = (t.control_off, None, t.text_secondary, None);

    let (fill, border, label_color, hover_fill) = if disabled {
        disabled_colors
    } else {
        (fill, border, label_color, hover_fill)
    };

    // The press: advance to the next item (beUI wraps when `cycle`).
    let press_next = if disabled { None } else { next_index };
    let on_press = move |s: &mut S| {
        if let Some(next) = press_next {
            on_change(s, next);
        }
    };

    // The shell: a pill whose width follows the label, gliding on beUI's
    // layout spring when the label's length changes (beUI's `layout` prop on
    // SPRING_LAYOUT), with the press squash on SPRING_PRESS.
    let mut shell = row()
        .key(key.clone())
        .role("button")
        .label(active.label.clone())
        .h(h)
        .px(px)
        .gap(gap)
        .radius(h / 2.0)
        .center_y()
        .fill(fill)
        .focusable(!disabled);
    if let Some(border) = border {
        shell = shell.border(1.0, border);
    }
    if let Some(hover_fill) = hover_fill {
        shell = shell.hover_fill(hover_fill);
    }
    if !disabled {
        shell = shell
            .motion(SPRING_LAYOUT)
            .press_scale(0.97)
            .press_motion(SPRING_PRESS, SPRING_PRESS)
            .on_press(on_press);
    }

    // The icon slot: 16 pt, clipped, keyed by value (beUI's ActionSwapIcon).
    if has_icon {
        let icon = active.icon.clone().unwrap_or_else(|| el());
        let (icon_in, icon_exit) = match animation {
            // beUI's icon blur lands from 0.25 scale; cascade maps to roll.
            SwapAnimation::Blur => (
                Transition::blur(SWAP_BLUR).combined(Transition::scale(ICON_BLUR_SCALE)),
                BLUR_EXIT,
            ),
            _ => (
                Transition::offset(0.0, ICON_ROLL).combined(Transition::blur(ROLL_BLUR)),
                ROLL_EXIT,
            ),
        };
        shell = shell.child(
            el().key(format!("{key}.icon"))
                .a11y_hidden()
                .size(icon_size, icon_size)
                .center()
                .clip_fade(0.0, 0.0, 0.0, 0.0)
                .child(
                    el().key(format!("{key}.icon.{value}"))
                        .transition(icon_in)
                        .transition_motion(SPRING_SWAP, icon_exit)
                        .child(icon),
                ),
        );
    }

    // The text slot: the invisible sizer keeps the slot wide for the active
    // label (so the incoming layer never reflows), and the keyed layer plays
    // the swap (beUI's ActionSwapText).
    if !icon_only {
        let text_el = active.label.clone();
        let slot = el()
            .key(format!("{key}.text"))
            .a11y_hidden()
            .clip_y()
            .child(
                text(text_el.clone())
                    .key(format!("{key}.sizer"))
                    .font(font)
                    .color(label_color)
                    .opacity(0.0),
            );
        let layer = match animation {
            // The label re-lands from 0.9 scale under a 2 px blur on the
            // swap spring; the outgoing layer blurs out to 0.96 over 0.16 s.
            SwapAnimation::Blur => el()
                .key(format!("{key}.text.{value}"))
                .absolute(0.0, 0.0)
                .transition(Transition::blur(SWAP_BLUR).combined(Transition::scale(0.9)))
                .transition_motion(SPRING_SWAP, BLUR_EXIT)
                .child(text(text_el).font(font).color(label_color)),
            // The label rolls in from 90 % below under a 3 px blur and out
            // through the top over 0.14 s.
            SwapAnimation::Roll => el()
                .key(format!("{key}.text.{value}"))
                .absolute(0.0, 0.0)
                .transition(Transition::asymmetric(
                    Transition::offset(0.0, ROLL_TRAVEL * line)
                        .combined(Transition::blur(ROLL_BLUR)),
                    Transition::offset(0.0, -ROLL_TRAVEL * line)
                        .combined(Transition::blur(ROLL_BLUR)),
                ))
                .transition_motion(SPRING_SWAP, ROLL_EXIT)
                .child(text(text_el).font(font).color(label_color)),
            // The label rolls one letter at a time, left to right: letters
            // keyed by position, staggered 0.025 s on enter and half that on
            // exit (beUI's CASCADE_LETTER_VARIANTS; exits at half the enter
            // stagger so the tail of the old label lingers briefly).
            SwapAnimation::Cascade => {
                let mut cascade = row()
                    .key(format!("{key}.cascade.{value}"))
                    .absolute(0.0, 0.0)
                    .gap(0.0);
                for (i, ch) in text_el.chars().enumerate() {
                    let d = i as f32 * CASCADE_STAGGER;
                    let shown = if ch == ' ' {
                        "\u{a0}".to_string()
                    } else {
                        ch.to_string()
                    };
                    cascade = cascade.child(
                        el().key(format!("{key}.cascade.{value}.c.{i}"))
                            .h(line)
                            .transition(Transition::asymmetric(
                                Transition::offset(0.0, CASCADE_TRAVEL * line)
                                    .combined(Transition::blur(ROLL_BLUR)),
                                Transition::offset(0.0, -CASCADE_TRAVEL * line)
                                    .combined(Transition::blur(ROLL_BLUR)),
                            ))
                            .transition_motion(SPRING_SWAP, BLUR_EXIT)
                            .enter_delay(d)
                            .exit_delay(d * 0.5)
                            .child(text(shown).font(font).color(label_color)),
                    );
                }
                cascade
            }
        };
        shell = shell.child(slot.child(layer));
    }

    shell
}

#[cfg(test)]
mod tests {
    use rune::{Color, Cx, Env, Runtime, Tx, col, el, text};

    use super::*;
    use crate::theme::theme;

    #[derive(Clone, Copy, Default, PartialEq)]
    struct S {
        value: usize,
        changes: u32,
        animation: SwapAnimation,
        cycle: bool,
        with_icons: bool,
    }

    impl S {
        fn simple(value: usize) -> S {
            S {
                value,
                changes: 0,
                animation: SwapAnimation::Blur,
                cycle: true,
                with_icons: false,
            }
        }
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let mut items = vec![
            SwapItem::new("play", "Play"),
            SwapItem::new("pause", "Pause"),
            SwapItem::new("stop", "Stop"),
        ];
        if s.with_icons {
            let colors = [
                Color {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                Color {
                    r: 0.0,
                    g: 0.0,
                    b: 1.0,
                    a: 1.0,
                },
                Color {
                    r: 0.0,
                    g: 1.0,
                    b: 0.0,
                    a: 1.0,
                },
            ];
            for (item, c) in items.iter_mut().zip(colors) {
                *item = item.clone().icon(el().size(16.0, 16.0).radius(8.0).fill(c));
            }
        }
        col()
            .size(360.0, 160.0)
            .center()
            .fill(t.bg)
            .child(action_swap(
                ActionSwap::new(items)
                    .key("swap")
                    .value(s.value)
                    .animation(s.animation)
                    .cycle(s.cycle),
                |s: &mut S, next: usize| {
                    s.value = next;
                    s.changes += 1;
                },
                &t,
            ))
    }

    fn runtime(s: S) -> Runtime<S> {
        let mut rt = Runtime::new(
            s,
            view,
            (360.0, 160.0),
            Env {
                system_dark: false,
                scale: 2.0,
            },
        );
        rt.frame(0.0);
        rt
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn try_info(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
    }

    fn press(rt: &mut Runtime<S>) {
        let (x, y) = rt.find("swap").unwrap_or((180.0, 80.0));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }

    fn settle(rt: &mut Runtime<S>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn the_pill_mounts_with_a_sizer_and_reports_presses() {
        let mut rt = runtime(S::simple(0));
        // The shell is a 40 pt pill with the active label visible.
        let shell = info(&rt, "swap");
        assert!(
            (shell.rect[3] - 40.0).abs() < 1.0,
            "medium height: {:?}",
            shell.rect
        );
        let layer = info(&rt, "swap.text.0");
        assert!(
            layer.opacity > 0.99,
            "the active label is lit: {}",
            layer.opacity
        );
        assert!(layer.blur < 0.01, "the label rests crisp");
        let sizer = info(&rt, "swap.sizer");
        assert!(sizer.opacity < 0.01, "the sizer rests invisible");
        // A press advances to item 1 and reports the change.
        press(&mut rt);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 1, "the press advanced to item 1");
        assert!(rt.state.changes >= 1, "on_change ran");
    }

    #[test]
    fn blur_swap_crosses_two_layers_on_the_swap_spring() {
        let mut rt = runtime(S::simple(0));
        press(&mut rt);
        // One frame in: the incoming layer is blurred and faint; the outgoing
        // one is still mounted, blurring out (beUI's blur variants).
        rt.frame(1.0 / 60.0);
        let incoming = info(&rt, "swap.text.1");
        assert!(
            incoming.blur > 0.5 && incoming.opacity < 0.9,
            "the incoming label lands blurred and faint: blur {} op {}",
            incoming.blur,
            incoming.opacity
        );
        let outgoing = try_info(&rt, "swap.text.0");
        assert!(
            outgoing.is_some(),
            "the outgoing label is still mounted mid-swap"
        );
        if let Some(out) = outgoing {
            assert!(out.blur > 0.1, "the outgoing label blurs out: {}", out.blur);
        }
        // Settled: the incoming layer is crisp and full, the outgoing gone.
        settle(&mut rt, 30);
        let landed = info(&rt, "swap.text.1");
        assert!(
            landed.blur < 0.01 && landed.opacity > 0.99,
            "the incoming label rests crisp: blur {} op {}",
            landed.blur,
            landed.opacity
        );
        assert!(try_info(&rt, "swap.text.0").is_none(), "the outgoing left");
    }

    #[test]
    fn roll_swap_rises_from_below_and_exits_through_the_top() {
        let mut rt = runtime(S {
            animation: SwapAnimation::Roll,
            ..S::simple(0)
        });
        let rest_y = info(&rt, "swap.text.0").rect[1];
        press(&mut rt);
        rt.frame(1.0 / 60.0);
        // The incoming layer starts below the line and the outgoing above.
        let incoming = info(&rt, "swap.text.1");
        assert!(
            incoming.rect[1] > rest_y + 5.0,
            "the incoming label starts below: {} vs {}",
            incoming.rect[1],
            rest_y
        );
        // The outgoing exit runs 0.14 s — sample once it has climbed clear.
        rt.frame(2.0 / 60.0);
        let outgoing = info(&rt, "swap.text.0");
        assert!(
            outgoing.rect[1] < rest_y - 5.0,
            "the outgoing label exits upward: {} vs {}",
            outgoing.rect[1],
            rest_y
        );
        // Settled on the line.
        settle(&mut rt, 30);
        let landed = info(&rt, "swap.text.1").rect[1];
        assert!(
            (landed - rest_y).abs() < 1.5,
            "the incoming label rests on the line: {} vs {}",
            landed,
            rest_y
        );
    }

    #[test]
    fn cascade_staggers_letters_left_to_right() {
        let mut rt = runtime(S {
            animation: SwapAnimation::Cascade,
            ..S::simple(0)
        });
        press(&mut rt);
        // Letter 0 enters first; a later position lags behind — beUI's
        // position × 0.025 s stagger.
        rt.frame(3.0 / 60.0);
        let early = info(&rt, "swap.cascade.1.c.0");
        let late = try_info(&rt, "swap.cascade.1.c.4");
        assert!(
            early.opacity > 0.05,
            "letter 0 is on its way in: {}",
            early.opacity
        );
        if let Some(late) = late {
            assert!(
                late.opacity < early.opacity || late.rect[1] > early.rect[1],
                "later letters lag behind: late {} vs early {}",
                late.opacity,
                early.opacity
            );
        }
        // Settled: all letters crisp on the line, spelling the new label.
        settle(&mut rt, 40);
        for i in 0..5 {
            let letter = info(&rt, &format!("swap.cascade.1.c.{i}"));
            assert!(
                letter.opacity > 0.99 && letter.blur < 0.01,
                "letter {i} rests crisp: op {} blur {}",
                letter.opacity,
                letter.blur
            );
        }
    }

    #[test]
    fn cycle_wraps_and_cycle_false_stops_at_the_end() {
        let mut rt = runtime(S::simple(2));
        // At the last item, a cycling press wraps to item 0.
        press(&mut rt);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.value, 0, "the press wrapped to item 0");
        // Without cycle the press stops advancing at the end.
        let mut rt2 = runtime(S {
            cycle: false,
            ..S::simple(2)
        });
        press(&mut rt2);
        rt2.frame(1.0 / 60.0);
        assert_eq!(rt2.state.changes, 0, "no advance without cycle at the end");
        assert_eq!(rt2.state.value, 2, "the value holds");
    }

    #[test]
    fn the_icon_slot_swaps_beside_the_label() {
        let mut rt = runtime(S {
            with_icons: true,
            ..S::simple(0)
        });
        // The icon slot is 16 pt with the active icon's layer keyed by value.
        let slot = info(&rt, "swap.icon");
        assert!(
            (slot.rect[2] - 16.0).abs() < 1.0,
            "the icon slot is 16 pt: {:?}",
            slot.rect
        );
        assert!(
            try_info(&rt, "swap.icon.0").is_some(),
            "icon layer 0 mounted"
        );
        // A press swaps both label and icon layers.
        press(&mut rt);
        rt.frame(1.0 / 60.0);
        assert!(
            try_info(&rt, "swap.icon.1").is_some(),
            "icon layer 1 mounted"
        );
        assert_eq!(rt.state.value, 1);
    }
}
