//! The beUI `Number Animation` section (beui.dev's motion/number page), ported
//! from React + Motion to Rune element builders.
//!
//! beUI ships three numbers here: a count-up (`AnimatedNumber`) that tweens
//! from the last value to the next and formats every frame, a `NumberTicker`
//! whose digits roll in slot-machine columns, and a `DigitSwap` that slides
//! fixed-slot glyphs through their slots when the text changes. This module
//! ports the two that are pure motion — [`ticker`] and [`digit_swap`] — and
//! defers the count-up: rendering `format(display)` each frame is live-text
//! territory (Rune's `LiveText` idiom is driven from background threads, which
//! is not deterministic under the headless `Runtime` the tests run on), and
//! the whole-number roll the ticker plays covers the same section's need.
//!
//! The ticker rebuilds beUI's `Digit` column with Rune's own transform lane:
//! each digit is a slot holding an invisible in-flow copy of its digit (the
//! real text baseline and width) and an absolutely positioned reel of faces
//! 0–9 shifted by [`El::offset`] to `−digit × line`. A change retargets the
//! offset on beUI's `0.9s ease-out` tween, so the reel glides through the
//! faces it passes — up as the number grows, down as it shrinks — and lands
//! exactly, the way beUI's `y: digit * -100%` animates. Slots are keyed by
//! place value from the right, so "9" → "10" keeps the ones column rolling
//! and mounts the new tens column on its left, while "10" → "9" drops the
//! tens column outright (beUI keys `g-${chars.length - 1 - i}` for the same
//! reason). Non-digits — separators, a decimal point, a sign — are static
//! slots that keep their natural width.
//!
//! Deferred from beUI's API with a note: `startOnView` / `animateOnMount` /
//! `stagger` are viewport- and mount-timing flourishes (the first roll plays
//! staggered per digit once the element scrolls into view), which need mount
//! memory the builder pattern doesn't carry — the Rune port mounts settled and
//! rolls on later changes, which is the observable steady state of both
//! settings; `blur` (a 10 px → 0 filter animation on each roll) waits for a
//! per-glyph filter lane; `format`/`locale` reduce to the [`Ticker::grouped`]
//! separator switch over the default fixed-decimal formatting.
//!
//! The swap rides the same child-swap idiom the [`crate::alert()`] icon slot
//! uses: the outgoing glyph lifts out on `child_exit` while the incoming one
//! slides in from the travel side, overlapping in place like beUI's
//! `AnimatePresence` `popLayout`, with beUI's `position * stagger` delay on
//! the way in. The first paint lands settled (Rune treats window-open as the
//! resting frame); every later mount plays the entrance.

use rune::tok::type_;
use rune::{
    Align, Anim, Color, Curve, Direction, Easing, El, TextStyle, Transition, el, row, text,
};

use crate::theme::BeuiTheme;

/// beUI's per-digit roll duration, in seconds (`duration` prop default).
const TICKER_DURATION: f32 = 0.9;
/// The swap's per-glyph duration, in seconds (`duration` prop default).
const SWAP_DURATION: f32 = 0.18;
/// The swap's delay between neighbouring glyphs, in seconds (`stagger` default).
const SWAP_STAGGER: f32 = 0.006;
/// How far a swap glyph travels, as a fraction of the line (beUI's ±45%).
const SWAP_TRAVEL: f32 = 0.45;

/// Knobs for [`ticker`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Ticker {
    key: String,
    value: f64,
    pad: Option<usize>,
    decimals: usize,
    duration: f32,
    prefix: String,
    suffix: String,
    grouped: bool,
    font: Option<TextStyle>,
    color: Option<Color>,
}

impl Ticker {
    /// A ticker for `value` on beUI's defaults: 0.9 s rolls, whole numbers,
    /// no padding or affixes.
    pub fn new(value: f64) -> Ticker {
        Ticker {
            key: "number".into(),
            value,
            pad: None,
            decimals: 0,
            duration: TICKER_DURATION,
            prefix: String::new(),
            suffix: String::new(),
            grouped: false,
            font: None,
            color: None,
        }
    }

    /// Names the ticker (its element key and the prefix of every slot key).
    /// Two tickers in one view need distinct names so their place keys don't
    /// collide.
    pub fn key(mut self, key: impl Into<String>) -> Ticker {
        self.key = key.into();
        self
    }

    /// Sets the number to show. Digits roll to it when it changes.
    pub fn value(mut self, value: f64) -> Ticker {
        self.value = value;
        self
    }

    /// Pads the formatted number with leading zeros to at least this many
    /// characters (beUI's `pad`) — "07" keeps two always-lit columns.
    pub fn pad(mut self, pad: usize) -> Ticker {
        self.pad = Some(pad);
        self
    }

    /// Fraction digits to keep (beUI's `decimals`): the value is rounded to
    /// this many places before it is laid out, and the decimal point is a
    /// static slot between the digit columns.
    pub fn decimals(mut self, places: usize) -> Ticker {
        self.decimals = places;
        self
    }

    /// Overrides the per-digit roll duration, in seconds (beUI's `duration`).
    pub fn duration(mut self, secs: f32) -> Ticker {
        self.duration = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            TICKER_DURATION
        };
        self
    }

    /// Static text before the number, such as `"$"`.
    pub fn prefix(mut self, prefix: impl Into<String>) -> Ticker {
        self.prefix = prefix.into();
        self
    }

    /// Static text after the number, such as `"%"`.
    pub fn suffix(mut self, suffix: impl Into<String>) -> Ticker {
        self.suffix = suffix.into();
        self
    }

    /// Inserts thousands separators into the integer part (beUI's `locale`
    /// grouping, rendered comma-style — the `LocaleProvider` tag itself is
    /// deferred).
    pub fn grouped(mut self, grouped: bool) -> Ticker {
        self.grouped = grouped;
        self
    }

    /// Overrides the digits' type. The line height of this style is the
    /// column pitch, so keep its `line_height` explicit when tuning.
    pub fn font(mut self, font: TextStyle) -> Ticker {
        self.font = Some(font);
        self
    }

    /// Overrides the digits' colour.
    pub fn color(mut self, color: Color) -> Ticker {
        self.color = Some(color);
        self
    }
}

/// Renders a beUI number ticker. The digits roll through slot-machine columns
/// on an ease-out tween: `Ticker::new(s.count as f64)` and a change of
/// `s.count` rolls the ones column through every face it passes, grows to the
/// left on "9" → "10" without re-keying the ones place, and shrinks by
/// dropping the excess columns outright.
///
/// ```rust,ignore
/// ticker(Ticker::new(s.total as f64).key("total").prefix("$").grouped(true), &t)
/// ```
pub fn ticker(cfg: Ticker, t: &BeuiTheme) -> El {
    let font = cfg.font.unwrap_or(type_::BODY);
    let color = cfg.color.unwrap_or(t.text);
    let h = font.line_px();
    let shown = format_number(&cfg);
    let glyphs: Vec<char> = shown.chars().collect();
    let readable = format!("{}{}{}", cfg.prefix, shown, cfg.suffix);
    // beUI reads left to right even in an RTL window, so 12 never reads 21.
    let mut root = row()
        .key(cfg.key.clone())
        .dir(Direction::Ltr)
        .role("text")
        .label(readable)
        .h(h)
        .a11y_hidden();
    if !cfg.prefix.is_empty() {
        root = root.child(static_glyph(
            format!("{}.pre", cfg.key),
            &cfg.prefix,
            font,
            color,
            h,
        ));
    }
    for (i, ch) in glyphs.iter().enumerate() {
        // beUI keys each glyph by place value from the right, so a digit that
        // keeps its place keeps its identity (and its roll) while longer
        // numbers add columns on the left.
        let place = glyphs.len() - 1 - i;
        root = root.child(if ch.is_ascii_digit() {
            digit_slot(&cfg.key, place, ch, font, color, h, cfg.duration)
        } else {
            static_glyph(
                format!("{}.{}", cfg.key, place),
                &ch.to_string(),
                font,
                color,
                h,
            )
        });
    }
    if !cfg.suffix.is_empty() {
        root = root.child(static_glyph(
            format!("{}.suf", cfg.key),
            &cfg.suffix,
            font,
            color,
            h,
        ));
    }
    root
}

/// One rolling column: an invisible in-flow digit for the real width and
/// baseline, and a clipped absolute reel of faces 0–9 offset to the digit.
fn digit_slot(
    key: &str,
    place: usize,
    digit: &char,
    font: TextStyle,
    color: Color,
    h: f32,
    duration: f32,
) -> El {
    // rune-kit's slot padding: 0.15 em each side so an italic overhang is
    // never cut, pulled back with negative margins so the advance is exact.
    let side = font.size * 0.15;
    // The soft edge mask, kept clear of the resting cap height (borrowed from
    // rune-kit's wheel): the reel blurs its edges while it rolls and the
    // resting glyph is untouched.
    let clear = ((h - 0.73 * font.size) * 0.5 - 0.5).max(0.0);
    let fade = (font.size * 0.12).max(2.5).min(clear).max(0.0);
    let reel_key = format!("{key}.{place}.t");
    let mut reel = el()
        .key(reel_key.clone())
        .absolute(0.0, 0.0)
        .w_full()
        .h(h)
        // The reel never resizes; only its offset moves.
        .frame_motion(Anim::INSTANT)
        // beUI's `y: digit * -100%`: face `digit` lines up with the slot.
        .offset(0.0, -(digit.to_digit(10).unwrap_or(0) as f32) * h)
        .offset_motion(Curve::tween_proportional(duration, Easing::EASE_OUT))
        .pixel_snap_offset(false)
        .transition(Transition::identity());
    for face in 0..=9u32 {
        reel = reel.child(
            text(face.to_string())
                .key(format!("{reel_key}.{face}"))
                .font(font)
                .color(color)
                .absolute(0.0, face as f32 * h)
                .w_full()
                .align(Align::Center)
                .transition(Transition::none())
                .a11y_hidden(),
        );
    }
    el().key(format!("{key}.{place}"))
        .h(h)
        .a11y_hidden()
        .px(side)
        .ml(-side)
        .mr(-side)
        .clip_soft(fade)
        .child(
            // The invisible in-flow digit gives the slot its real width and
            // text baseline, as beUI's hidden sizer does.
            text(digit.to_string())
                .key(format!("{key}.{place}.w"))
                .font(font)
                .opacity(0.0)
                .a11y_hidden(),
        )
        .child(reel)
}

/// A static slot: prefix, suffix, sign, grouping separator or decimal point.
/// It keeps its natural width and never animates (beUI renders non-digits as
/// plain inline spans between the columns).
fn static_glyph(key: String, glyph: &str, font: TextStyle, color: Color, h: f32) -> El {
    el().key(key)
        .h(h)
        .a11y_hidden()
        .child(text(glyph.to_string()).font(font).color(color))
}

/// beUI's formatting: round to `decimals`, fixed-notation, then optional
/// thousands grouping, then zero padding (its `padStart` runs on the whole
/// string).
fn format_number(cfg: &Ticker) -> String {
    let factor = 10f64.powi(cfg.decimals.min(9) as i32);
    let rounded = (cfg.value * factor).round() / factor;
    let mut shown = format!("{:.*}", cfg.decimals, rounded);
    if cfg.grouped {
        shown = group_thousands(&shown);
    }
    if let Some(pad) = cfg.pad {
        while shown.chars().count() < pad {
            shown.insert(0, '0');
        }
    }
    shown
}

/// Inserts `,` between every three digits of the integer part (a leading sign
/// stays put).
fn group_thousands(shown: &str) -> String {
    let (sign, rest) = match shown.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", shown),
    };
    let (int_part, frac) = match rest.split_once('.') {
        Some((int_part, frac)) => (int_part, Some(frac)),
        None => (rest, None),
    };
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    let digits = int_part.len();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (digits - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let mut out = format!("{sign}{grouped}");
    if let Some(frac) = frac {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Direction the next swap glyph enters from (beUI's `DigitSwapDirection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwapDirection {
    /// Glyphs travel upward: the new one enters from below (default).
    #[default]
    Up,
    /// Glyphs travel downward: the new one enters from above.
    Down,
}

/// Knobs for [`digit_swap`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct DigitSwap {
    key: String,
    value: String,
    animation_key: Option<String>,
    direction: SwapDirection,
    duration: f32,
    stagger: f32,
    suffix_length: usize,
    suffix_color: Option<Color>,
    font: Option<TextStyle>,
    color: Option<Color>,
}

impl DigitSwap {
    /// Fixed slots for `value` on beUI's defaults: 0.18 s swaps, 6 ms
    /// neighbour stagger, glyphs travelling upward.
    pub fn new(value: impl Into<String>) -> DigitSwap {
        DigitSwap {
            key: "digits".into(),
            value: value.into(),
            animation_key: None,
            direction: SwapDirection::Up,
            duration: SWAP_DURATION,
            stagger: SWAP_STAGGER,
            suffix_length: 0,
            suffix_color: None,
            font: None,
            color: None,
        }
    }

    /// Names the swap (its element key and every slot key's prefix).
    pub fn key(mut self, key: impl Into<String>) -> DigitSwap {
        self.key = key.into();
        self
    }

    /// Sets the text in the slots. Each glyph that changed slides through its
    /// slot; unchanged characters hold still.
    pub fn value(mut self, value: impl Into<String>) -> DigitSwap {
        self.value = value.into();
        self
    }

    /// Replays every glyph on the next change, even the characters the value
    /// itself didn't touch (beUI's `animationKey`) — flip it to re-run a
    /// reveal whose text stayed the same.
    pub fn animation_key(mut self, key: impl Into<String>) -> DigitSwap {
        self.animation_key = Some(key.into());
        self
    }

    /// Sets the direction the next glyph enters from.
    pub fn direction(mut self, direction: SwapDirection) -> DigitSwap {
        self.direction = direction;
        self
    }

    /// Overrides the per-glyph duration, in seconds (beUI's `duration`).
    pub fn duration(mut self, secs: f32) -> DigitSwap {
        self.duration = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            SWAP_DURATION
        };
        self
    }

    /// Overrides the delay between neighbouring glyphs, in seconds (beUI's
    /// `stagger`) — it applies on every change, keyed by position.
    pub fn stagger(mut self, secs: f32) -> DigitSwap {
        self.stagger = if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            SWAP_STAGGER
        };
        self
    }

    /// The last `n` characters ride [`DigitSwap::suffix_color`] (beUI's
    /// `suffixLength` + `suffixClassName`).
    pub fn suffix_length(mut self, n: usize) -> DigitSwap {
        self.suffix_length = n;
        self
    }

    /// The colour for the trailing `suffix_length` glyphs.
    pub fn suffix_color(mut self, color: Color) -> DigitSwap {
        self.suffix_color = Some(color);
        self
    }

    /// Overrides the glyphs' type.
    pub fn font(mut self, font: TextStyle) -> DigitSwap {
        self.font = Some(font);
        self
    }

    /// Overrides the glyphs' colour.
    pub fn color(mut self, color: Color) -> DigitSwap {
        self.color = Some(color);
        self
    }
}

/// Renders beUI's fixed-slot glyph swap: `DigitSwap::new("GATE 07")` and a new
/// value slide every changed glyph through its slot — the outgoing one lifts
/// out to the far side while fading, the incoming one slides in from the near
/// side, 45 % of the line either way, overlapping in place like beUI's
/// `popLayout` swap. Unchanged characters keep their slot and never re-run.
///
/// ```rust,ignore
/// digit_swap(
///     DigitSwap::new(format!("GATE {:02}", s.gate))
///         .key("gate")
///         .suffix_length(2)
///         .suffix_color(t.accent),
///     &t,
/// )
/// ```
pub fn digit_swap(cfg: DigitSwap, t: &BeuiTheme) -> El {
    let font = cfg.font.unwrap_or(type_::BODY);
    let color = cfg.color.unwrap_or(t.text);
    let h = font.line_px();
    let travel = SWAP_TRAVEL * h;
    // beUI's enter and exit share one tween (`duration`, EASE_OUT); only the
    // travel side flips with the direction.
    let curve = Curve::tween(cfg.duration, Easing::EASE_OUT);
    let (enter_dy, exit_dy) = match cfg.direction {
        SwapDirection::Up => (travel, -travel),
        SwapDirection::Down => (-travel, travel),
    };
    let enter_fx = Transition::offset(0.0, enter_dy).combined(Transition::opacity());
    let exit_fx = Transition::offset(0.0, exit_dy).combined(Transition::opacity());

    let glyphs: Vec<char> = cfg.value.chars().collect();
    let suffix_start = glyphs.len().saturating_sub(cfg.suffix_length);
    let mut root = row()
        .key(cfg.key.clone())
        .role("text")
        .label(cfg.value.clone())
        .h(h)
        .a11y_hidden();
    for (pos, ch) in glyphs.iter().enumerate() {
        // A space keeps its slot width without collapsing: beUI swaps in a
        // no-break space for the same reason.
        let shown = if *ch == ' ' {
            "\u{a0}".to_string()
        } else {
            ch.to_string()
        };
        let tinted = if pos >= suffix_start {
            cfg.suffix_color.unwrap_or(color)
        } else {
            color
        };
        // beUI keys `id-character-animationKey`, so a changed character (or a
        // bumped animation key) remounts its slot and replays the swap.
        let glyph_key = match &cfg.animation_key {
            Some(k) => format!("{}.g.{}.{}.{}", cfg.key, pos, ch, k),
            None => format!("{}.g.{}.{}", cfg.key, pos, ch),
        };
        root = root.child(
            el().key(format!("{}.s.{}", cfg.key, pos))
                .h(h)
                .a11y_hidden()
                .child_exit(exit_fx)
                .child_exit_motion(curve)
                .child(
                    text(shown)
                        .key(glyph_key)
                        .font(font)
                        .color(tinted)
                        .transition(enter_fx)
                        .transition_motion(curve, curve)
                        .enter_delay(pos as f32 * cfg.stagger),
                ),
        );
    }
    root
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        count: u32,
        code: usize,
    }

    const CODES: [&str; 2] = ["GATE 07", "GATE 14"];

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        button(
                            "-",
                            Button::new().size(ButtonSize::Small),
                            |s: &mut S| s.count = s.count.saturating_sub(1),
                            &t,
                        )
                        .key("dec"),
                    )
                    .child(ticker(Ticker::new(f64::from(4 + s.count)).key("count"), &t))
                    .child(
                        button(
                            "+",
                            Button::new().size(ButtonSize::Small),
                            |s: &mut S| s.count += 1,
                            &t,
                        )
                        .key("inc"),
                    ),
            )
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(digit_swap(
                        DigitSwap::new(CODES[s.code.min(CODES.len() - 1)])
                            .key("code")
                            .stagger(0.05)
                            .suffix_length(2)
                            .suffix_color(t.accent),
                        &t,
                    ))
                    .child(
                        button(
                            "Next",
                            Button::new().size(ButtonSize::Small),
                            |s: &mut S| s.code = (s.code + 1) % CODES.len(),
                            &t,
                        )
                        .key("next"),
                    ),
            )
    }

    use crate::{Button, ButtonSize, button};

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

    fn press(rt: &mut Runtime<S>, label: &str) {
        let (x, y) = rt.find(label).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    #[test]
    fn a_change_rolls_the_column_through_and_lands_exact() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 200.0), env);
        rt.frame(0.0);

        let root = info(&rt, "count");
        assert_eq!(root.role, "text", "the ticker announces itself as text");
        assert_eq!(root.label.as_deref(), Some("4"), "and reads its value");

        // At rest the face the slot shows sits exactly in the slot.
        let slot = info(&rt, "count.0");
        let face4 = info(&rt, "count.0.t.4");
        let face5 = info(&rt, "count.0.t.5");
        assert!(
            (face4.rect[1] - slot.rect[1]).abs() < 0.5,
            "face 4 rests in the slot: {} vs {}",
            face4.rect[1],
            slot.rect[1]
        );
        let rest_gap = face5.rect[1] - face4.rect[1];
        assert!(
            (rest_gap - slot.rect[3]).abs() < 0.5,
            "faces sit one line apart at the line pitch: {rest_gap} vs {}",
            slot.rect[3]
        );

        press(&mut rt, "inc");
        rt.frame(0.0);
        for _ in 0..12 {
            rt.frame(1.0 / 60.0);
        }
        let mid4 = info(&rt, "count.0.t.4");
        let mid_slot = info(&rt, "count.0");
        assert!(
            mid4.rect[1] < mid_slot.rect[1] - 0.25 * rest_gap,
            "face 4 is on its way up: {} vs slot {}",
            mid4.rect[1],
            mid_slot.rect[1]
        );
        assert!(
            mid4.rect[1] > mid_slot.rect[1] - rest_gap,
            "but has not passed face 5 yet: {} vs {}",
            mid4.rect[1],
            mid_slot.rect[1] - rest_gap
        );

        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let done_slot = info(&rt, "count.0");
        let done4 = info(&rt, "count.0.t.4");
        let done5 = info(&rt, "count.0.t.5");
        assert_eq!(
            info(&rt, "count").label.as_deref(),
            Some("5"),
            "the label reads the new value"
        );
        assert!(
            (done4.rect[1] - (done_slot.rect[1] - rest_gap)).abs() < 0.5,
            "face 4 came to rest one line above the slot: {} vs {}",
            done4.rect[1],
            done_slot.rect[1] - rest_gap
        );
        assert!(
            (done5.rect[1] - done_slot.rect[1]).abs() < 0.5,
            "face 5 rests in the slot: {} vs {}",
            done5.rect[1],
            done_slot.rect[1]
        );
    }

    #[test]
    fn growing_keeps_the_ones_place_and_mounts_a_tens_column() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 200.0), env);
        rt.frame(0.0);
        press(&mut rt, "inc");
        press(&mut rt, "inc");
        press(&mut rt, "inc");
        press(&mut rt, "inc");
        press(&mut rt, "inc");
        // 4 + 5 = 9: still a single column.
        rt.frame(0.0);
        assert!(try_info(&rt, "count.1").is_none(), "9 shows one column");
        press(&mut rt, "inc");

        for _ in 0..90 {
            rt.frame(1.0 / 60.0);
        }
        // 10: the ones place (place 0) is the same keyed slot it always was
        // and the tens place mounted beside it.
        let ones = info(&rt, "count.0");
        let tens = info(&rt, "count.1");
        assert_eq!(
            info(&rt, "count").label.as_deref(),
            Some("10"),
            "the label reads the grown number"
        );
        let ones_face = info(&rt, "count.0.t.0");
        let tens_face = info(&rt, "count.1.t.1");
        assert!(
            (ones_face.rect[1] - ones.rect[1]).abs() < 0.5,
            "the ones column rests on face 0"
        );
        assert!(
            (tens_face.rect[1] - tens.rect[1]).abs() < 0.5,
            "the new tens column rests on face 1"
        );
        assert!(
            tens.rect[0] < ones.rect[0],
            "the tens column sits to the left of the ones column"
        );
    }

    #[test]
    fn shrinking_drops_the_tens_column_outright() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 200.0), env);
        rt.frame(0.0);
        for _ in 0..6 {
            press(&mut rt, "inc");
        }
        rt.frame(0.0);
        assert!(try_info(&rt, "count.1").is_some(), "10 shows two columns");
        press(&mut rt, "dec");
        for _ in 0..90 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(
            info(&rt, "count").label.as_deref(),
            Some("9"),
            "back to one digit"
        );
        assert!(
            try_info(&rt, "count.1").is_none(),
            "the tens column unmounted without an exit"
        );
        let ones = info(&rt, "count.0");
        let ones_face = info(&rt, "count.0.t.9");
        assert!(
            (ones_face.rect[1] - ones.rect[1]).abs() < 0.5,
            "the ones column rolled down to face 9"
        );
    }

    #[test]
    fn a_swap_slides_the_changed_glyph_and_tints_the_suffix() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 200.0), env);
        rt.frame(0.0);

        let t = crate::theme::theme(false);
        let root = info(&rt, "code");
        assert_eq!(root.role, "text", "the swap announces itself as text");
        assert_eq!(root.label.as_deref(), Some("GATE 07"));
        assert_eq!(
            info(&rt, "code.g.6.7").text_color,
            Some(t.accent),
            "the last two glyphs ride the suffix colour"
        );
        assert_ne!(
            info(&rt, "code.g.0.G").text_color,
            Some(t.accent),
            "the leading glyphs keep the base colour"
        );

        press(&mut rt, "next");
        rt.frame(0.0);
        // "GATE 07" → "GATE 14": the tens glyph changed (0 → 1) and the ones
        // glyph changed (7 → 4); the unchanged letters keep their slots.
        let old_ones = try_info(&rt, "code.g.6.7");
        let new_ones = info(&rt, "code.g.6.4");
        if let Some(old_ones) = old_ones {
            assert!(old_ones.exiting, "the outgoing glyph is playing its exit");
            assert!(
                old_ones.rect[1] < new_ones.rect[1] - 0.1,
                "and it lifts upward (direction up): {} vs {}",
                old_ones.rect[1],
                new_ones.rect[1]
            );
        }
        let slot = info(&rt, "code.s.6");
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let done = info(&rt, "code.g.6.4");
        assert!(
            (done.rect[1] - slot.rect[1]).abs() < 0.5,
            "the incoming glyph rests in its slot: {} vs {}",
            done.rect[1],
            slot.rect[1]
        );
        assert!(
            try_info(&rt, "code.g.6.7").is_none(),
            "the outgoing glyph is gone once the exit lands"
        );
        assert_eq!(
            info(&rt, "code").label.as_deref(),
            Some("GATE 14"),
            "and the label reads the new code"
        );
    }

    #[test]
    fn direction_down_flips_the_travel() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        fn down_view(s: &S, _: &mut Cx<S>) -> El {
            let t = crate::theme::theme(false);
            col()
                .w_full()
                .h_full()
                .center()
                .gap(12.0)
                .child(digit_swap(
                    DigitSwap::new(CODES[s.code.min(CODES.len() - 1)])
                        .key("code")
                        .direction(SwapDirection::Down)
                        .stagger(0.0),
                    &t,
                ))
                .child(
                    button(
                        "Next",
                        Button::new().size(ButtonSize::Small),
                        |s: &mut S| s.code = (s.code + 1) % CODES.len(),
                        &t,
                    )
                    .key("next"),
                )
        }
        let mut rt = Runtime::new(S::default(), down_view, (360.0, 120.0), env);
        rt.frame(0.0);
        press(&mut rt, "next");
        rt.frame(0.0);
        let old_ones = try_info(&rt, "code.g.6.7");
        let new_ones = info(&rt, "code.g.6.4");
        if let Some(old_ones) = old_ones {
            assert!(
                old_ones.rect[1] > new_ones.rect[1],
                "direction down lifts the incoming glyph from above, so the \
                 outgoing one departs downward: {} vs {}",
                old_ones.rect[1],
                new_ones.rect[1]
            );
        }
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let slot = info(&rt, "code.s.6");
        let done = info(&rt, "code.g.6.4");
        assert!(
            (done.rect[1] - slot.rect[1]).abs() < 0.5,
            "the glyph still lands in its slot: {} vs {}",
            done.rect[1],
            slot.rect[1]
        );
    }
}
