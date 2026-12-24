//! The beUI `Text Animation` section (beui.dev's motion/text-animation page),
//! ported from React + Motion to Rune element builders.
//!
//! beUI ships five texts here: a `TextReveal` whose words or characters rise
//! in one after another with a soft blur, a `TextCascade` whose letters roll
//! to the new value left to right, a `TextShimmer`, a `TextScramble` and the
//! Dia piece. This module ports the two that are pure motion over keyed
//! children — [`text_reveal`] and [`text_cascade`] — and defers the rest:
//! the scramble churns random glyphs every frame until the text settles
//! (live-text territory, the same per-frame render the number port deferred
//! the count-up for), the shimmer sweeps a gradient highlight across the
//! glyphs (a paint lane, not a motion lane), and the Dia piece has no mapping
//! yet; the roadmap rows carry the notes.
//!
//! The reveal rebuilds beUI's `motion.span` units with Rune's own transform
//! lanes. Each unit is a keyed box carrying the rise — an [`El::offset`]
//! insertion transition resolved against beUI's heavier-than-controls
//! [`SPRING_REVEAL`] spring — with the text nested inside it on a second
//! lane: a blur-plus-fade insertion transition on beUI's exact
//! `cubic-bezier(0.16, 1, 0.3, 1)` timing. The split exists because Rune's
//! kit rules keep sliding content sharp (blur is a non-travelling lane), so
//! the rise and the blur cannot share one element; beUI plays the two on one
//! unit with per-property transitions (y on the spring, opacity 0.7 s, blur
//! 0.9 s). Rune drives one presence track per element, so the fade rides the
//! 0.9 s blur curve instead of its own 0.7 s — a longer tail by a fifth of a
//! second, imperceptible on a rise this slow. The 12 px default blur starts
//! past Rune's 4 pt Gaussian ceiling and clamps to it. Units are keyed
//! `text-occurrence` per line like beUI's `${unit}-${count}`, so a text
//! change remounts only the units whose words changed — each replaying with
//! its index's `delay + i × stagger` — and the exit is instant, which is
//! React unmounting the old word with no `AnimatePresence` in the way. Word
//! groups carry their trailing whitespace (beUI's `/\S+\s*|\s+/` tokenizer),
//! and in char mode each group is its own non-wrapping row inside the line's
//! [`El::flex_wrap`] row, so a long line wraps between words instead of
//! mid-word the way beUI's inline-block words do.
//!
//! The cascade rides the digit-swap idiom from [`crate::number`]: letters are
//! keyed `char-position`, so unchanged glyphs hold still while a changed one
//! exits upward (−105 % of the line, beUI's 0.16 s ease-out) and the new one
//! slides in from below (+105 %) on the [`SPRING_SWAP`] spring, with beUI's
//! position × 0.025 s stagger on both sides through per-letter
//! [`El::enter_delay`] and [`El::exit_delay`] holds. The enter side keeps
//! beUI's 3 px glyph blur on the nested text; the exit side slides sharp,
//! because a removed letter's travel is owned by its own transition and that
//! lane cannot carry a blur.
//!
//! Deferred from beUI's API with a note: `whileInView` / `once` are
//! viewport-timing flourishes (the same mount-memory class as the number
//! port's `startOnView`), and the `as` / `children` props have no builder
//! mapping — the caller nests the returned element wherever the element type
//! would have gone. The first paint lands settled (Rune treats window-open as
//! the resting frame); every later mount plays the entrance, which is what
//! beUI's replay button shows — the port exposes it as the
//! [`TextReveal::animation_key`] suffix, the digit-swap replay knob.

use std::collections::HashMap;

use rune::tok::type_;
use rune::{Anim, Color, Curve, Easing, El, Spring, TextStyle, Transition, col, el, row, text};

use crate::motion::{SPRING_REVEAL, SPRING_SWAP};
use crate::theme::BeuiTheme;

/// beUI's `EASE_OUT` (lib/ease.ts): `cubic-bezier(0.16, 1, 0.3, 1)` — the
/// exact curve, not Rune's built-in ease-out preset.
const EASE_OUT: Easing = Easing::cubic(0.16, 1.0, 0.3, 1.0);

/// beUI's default delay between reveal units, in seconds (`stagger` prop).
const REVEAL_STAGGER: f32 = 0.09;
/// beUI's default starting blur, in px (`blur` prop) — clamped to Rune's
/// 4 pt Gaussian ceiling when it builds the lane.
const REVEAL_BLUR: f32 = 12.0;
/// beUI's default rise, as a fraction of the unit's own height (`yOffset`'s
/// `"40%"` form).
const REVEAL_TRAVEL: f32 = 0.4;
/// The blur lane's duration, in seconds (beUI's `filter` tween; the fade
/// rides this lane — see the module notes).
const REVEAL_BLUR_TIME: f32 = 0.9;
const REVEAL_FADE: Curve = Curve::Tween {
    duration: REVEAL_BLUR_TIME,
    easing: EASE_OUT,
};

/// beUI's delay between neighbouring cascade letters, in seconds
/// (`CASCADE_STAGGER` in action-swap.tsx).
const CASCADE_STAGGER: f32 = 0.025;
/// How far a cascade letter travels, as a fraction of the line (±105 %).
const CASCADE_TRAVEL: f32 = 1.05;
/// The cascade exit duration, in seconds (beUI's `exit.transition`).
const CASCADE_EXIT: f32 = 0.16;
/// The cascade's glyph blur, in px (beUI's `ROLL_BLUR`).
const CASCADE_BLUR: f32 = 3.0;

/// Whether [`text_reveal`] animates whole words or single characters
/// (beUI's `split` prop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Split {
    /// One unit per word, with the whitespace that follows it (default).
    #[default]
    Word,
    /// One unit per character; words stay together and lines wrap between
    /// them.
    Char,
}

/// How far below its rest a reveal unit starts (beUI's `yOffset`, a length or
/// a percent of the unit's own height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum YTravel {
    /// A fraction of the unit's line height (beUI's `"40%"` form).
    Fraction(f32),
    /// Points (beUI's numeric form).
    Px(f32),
}

impl Default for YTravel {
    fn default() -> Self {
        YTravel::Fraction(REVEAL_TRAVEL)
    }
}

/// Knobs for [`text_reveal`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct TextReveal {
    key: String,
    lines: Vec<String>,
    split: Split,
    stagger: f32,
    delay: f32,
    blur: f32,
    y_offset: YTravel,
    spring: Spring,
    animation_key: Option<String>,
    font: Option<TextStyle>,
    color: Option<Color>,
}

impl TextReveal {
    /// A reveal for one line of text on beUI's defaults: word split, 0.09 s
    /// stagger, no lead delay, 12 px start blur (clamped to Rune's 4 pt
    /// ceiling), rising from 40 % of the line on the reveal spring.
    pub fn new(text: impl Into<String>) -> TextReveal {
        TextReveal {
            key: "reveal".into(),
            lines: vec![text.into()],
            split: Split::Word,
            stagger: REVEAL_STAGGER,
            delay: 0.0,
            blur: REVEAL_BLUR,
            y_offset: YTravel::default(),
            spring: SPRING_REVEAL,
            animation_key: None,
            font: None,
            color: None,
        }
    }

    /// Names the reveal (its element key and the prefix of every unit key).
    pub fn key(mut self, key: impl Into<String>) -> TextReveal {
        self.key = key.into();
        self
    }

    /// Appends another line (beUI's `text` array form — each string renders
    /// as its own block line, and the stagger flows on across all of them).
    pub fn line(mut self, line: impl Into<String>) -> TextReveal {
        self.lines.push(line.into());
        self
    }

    /// Animates word by word or character by character (beUI's `split`).
    pub fn split(mut self, split: Split) -> TextReveal {
        self.split = split;
        self
    }

    /// Overrides the delay between neighbouring units, in seconds (beUI's
    /// `stagger`).
    pub fn stagger(mut self, secs: f32) -> TextReveal {
        self.stagger = if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            REVEAL_STAGGER
        };
        self
    }

    /// Delays the first unit, in seconds (beUI's `delay`); every later unit
    /// shifts by the same amount.
    pub fn delay(mut self, secs: f32) -> TextReveal {
        self.delay = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            0.0
        };
        self
    }

    /// Sets the starting blur of each unit, in px (beUI's `blur`). Rune's
    /// Gaussian lane tops out at 4 pt, so stronger starts clamp there.
    pub fn blur(mut self, px: f32) -> TextReveal {
        self.blur = if px.is_finite() && px > 0.0 {
            px.min(4.0)
        } else {
            0.0
        };
        self
    }

    /// Sets how far below its rest each unit starts (beUI's `yOffset`).
    pub fn y_offset(mut self, travel: YTravel) -> TextReveal {
        self.y_offset = travel;
        self
    }

    /// Overrides the rise spring with a resolved one (beUI's `spring`
    /// `{stiffness, damping, mass}` override resolves through
    /// ω = √(k/m), ζ = c/2√(km), duration = 2π/ω, bounce = 1/ζ − 1 — the
    /// same arithmetic [`SPRING_REVEAL`] documents).
    pub fn spring(mut self, spring: Spring) -> TextReveal {
        self.spring = spring;
        self
    }

    /// Replays every unit on the next build, even the ones the text itself
    /// didn't change (beUI's demo re-keys the tree to replay) — bump it to
    /// run the reveal again.
    pub fn animation_key(mut self, key: impl Into<String>) -> TextReveal {
        self.animation_key = Some(key.into());
        self
    }

    /// Overrides the units' type. The line height of this style is the rise
    /// pitch, so keep its `line_height` explicit when tuning.
    pub fn font(mut self, font: TextStyle) -> TextReveal {
        self.font = Some(font);
        self
    }

    /// Overrides the units' colour.
    pub fn color(mut self, color: Color) -> TextReveal {
        self.color = Some(color);
        self
    }
}

/// Renders a beUI text reveal: `TextReveal::new("Motion that feels").line("considered.")`
/// rises its words in one after another, each drifting up from 40 % of the
/// line while unblurring, on the heavier reveal spring. A text change
/// remounts only the units whose words changed; bump
/// [`TextReveal::animation_key`] to replay the whole thing.
///
/// ```rust,ignore
/// text_reveal(
///     TextReveal::new("Motion that feels")
///         .line("considered.")
///         .key("head")
///         .font(title_font),
///     &t,
/// )
/// ```
pub fn text_reveal(cfg: TextReveal, t: &BeuiTheme) -> El {
    let font = cfg.font.unwrap_or(type_::BODY);
    let color = cfg.color.unwrap_or(t.text);
    let h = font.line_px();
    let travel = match cfg.y_offset {
        YTravel::Fraction(f) => f * h,
        YTravel::Px(p) => p,
    };
    // The two lanes: the unit box rises on the spring, the nested text
    // unblurs (and fades) on beUI's exact ease-out. See the module notes for
    // why the fade rides the blur lane.
    let rise_fx = Transition::offset(0.0, travel);
    let readable = cfg.lines.join(" ");
    let mut root = col()
        .key(cfg.key.clone())
        .role("text")
        .label(readable)
        .a11y_hidden();
    let mut unit_index = 0usize;
    for (li, line) in cfg.lines.iter().enumerate() {
        // beUI counts each unit text's occurrences per line and keys
        // `${unit}-${count}`, so a changed word remounts while a word that
        // keeps its text keeps its identity even when it shifts position.
        let mut counts: HashMap<String, usize> = HashMap::new();
        let line_key = format!("{}.l.{}", cfg.key, li);
        let mut line_el = row().key(line_key.clone()).w_full().flex_wrap();
        // beUI's tokenizer: words with the whitespace that follows them, runs
        // of whitespace surviving on their own.
        for (gi, group) in to_word_groups(line).into_iter().enumerate() {
            match cfg.split {
                Split::Word => {
                    let d = cfg.delay + unit_index as f32 * cfg.stagger;
                    unit_index += 1;
                    let occ = counts.entry(group.clone()).or_insert(0);
                    *occ += 1;
                    line_el = line_el.child(reveal_unit(
                        &cfg.key,
                        cfg.animation_key.as_deref(),
                        &group,
                        *occ - 1,
                        d,
                        font,
                        color,
                        cfg.blur,
                        &rise_fx,
                        cfg.spring,
                    ));
                }
                Split::Char => {
                    // Characters animate one at a time, but each word (plus
                    // the space that follows it) sits in its own row so a
                    // long line wraps between words instead of mid-word.
                    let mut group_el = row().key(format!("{line_key}.g.{gi}"));
                    for ch in group.chars() {
                        let d = cfg.delay + unit_index as f32 * cfg.stagger;
                        unit_index += 1;
                        let ch_str = ch.to_string();
                        let occ = counts.entry(ch_str.clone()).or_insert(0);
                        *occ += 1;
                        group_el = group_el.child(reveal_unit(
                            &cfg.key,
                            cfg.animation_key.as_deref(),
                            &ch_str,
                            *occ - 1,
                            d,
                            font,
                            color,
                            cfg.blur,
                            &rise_fx,
                            cfg.spring,
                        ));
                    }
                    line_el = line_el.child(group_el);
                }
            }
        }
        root = root.child(line_el);
    }
    root
}

/// One reveal unit: a keyed box that rises from `travel` below its rest on
/// the spring, with the text nested inside it on the blur-plus-fade lane.
/// The key carries the unit text and its per-line occurrence (beUI's
/// `${unit}-${count}`), plus the animation key when one is set, so only a
/// changed word — or a bumped replay — remounts and plays again. The exit is
/// instant: React unmounts the old word with no `AnimatePresence` in the way.
#[allow(clippy::too_many_arguments)]
fn reveal_unit(
    root_key: &str,
    animation_key: Option<&str>,
    unit: &str,
    occ: usize,
    delay: f32,
    font: TextStyle,
    color: Color,
    blur: f32,
    rise_fx: &Transition,
    spring: Spring,
) -> El {
    // A space keeps its slot width without collapsing: the ports swap in a
    // no-break space for the same reason beUI's trailing whitespace survives
    // the tokenizer.
    let shown = unit.replace(' ', "\u{a0}");
    let unit_key = format!(
        "{root_key}.u.{shown}.{occ}{}",
        match animation_key {
            Some(k) => format!(".{k}"),
            None => String::new(),
        }
    );
    el().key(unit_key.clone())
        .a11y_hidden()
        .transition(*rise_fx)
        .transition_motion(spring, Anim::INSTANT)
        .enter_delay(delay)
        .child(
            text(shown)
                .key(format!("{unit_key}.t"))
                .font(font)
                .color(color)
                .transition(Transition::blur(blur))
                .transition_motion(REVEAL_FADE, Anim::INSTANT)
                .enter_delay(delay),
        )
}

/// beUI's `/\S+\s*|\s+/g` tokenizer: a line becomes the words it is made of,
/// each carrying the whitespace that follows it; runs of whitespace survive
/// as their own group rather than collapsing.
fn to_word_groups(line: &str) -> Vec<String> {
    let mut groups = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let start_ws = rest.chars().next().is_some_and(char::is_whitespace);
        let run_end = rest
            .char_indices()
            .position(|(_, c)| c.is_whitespace() != start_ws)
            .unwrap_or(rest.len());
        if start_ws {
            // `\s+`: the whitespace run alone.
            groups.push(rest[..run_end].to_string());
            rest = &rest[run_end..];
        } else {
            // `\S+\s*`: the word plus the whole whitespace run that follows
            // it, so the space rides inside the word's animated unit.
            let after = &rest[run_end..];
            let ws_end = after
                .char_indices()
                .position(|(_, c)| !c.is_whitespace())
                .unwrap_or(after.len());
            let end = run_end + ws_end;
            groups.push(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    groups
}

/// Knobs for [`text_cascade`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct TextCascade {
    key: String,
    value: String,
    animation_key: Option<String>,
    stagger: f32,
    duration: f32,
    font: Option<TextStyle>,
    color: Option<Color>,
}

impl TextCascade {
    /// A cascade for `value` on beUI's defaults: 0.025 s neighbour stagger,
    /// letters travelling ±105 % of the line, 0.16 s exits.
    pub fn new(value: impl Into<String>) -> TextCascade {
        TextCascade {
            key: "cascade".into(),
            value: value.into(),
            animation_key: None,
            stagger: CASCADE_STAGGER,
            duration: CASCADE_EXIT,
            font: None,
            color: None,
        }
    }

    /// Names the cascade (its element key and every letter key's prefix).
    pub fn key(mut self, key: impl Into<String>) -> TextCascade {
        self.key = key.into();
        self
    }

    /// Sets the text in the letters. Each letter that changed rolls through
    /// its slot; unchanged characters hold still.
    pub fn value(mut self, value: impl Into<String>) -> TextCascade {
        self.value = value.into();
        self
    }

    /// Replays every letter on the next change, even the characters the value
    /// itself didn't touch (beUI's `animationKey`).
    pub fn animation_key(mut self, key: impl Into<String>) -> TextCascade {
        self.animation_key = Some(key.into());
        self
    }

    /// Overrides the delay between neighbouring letters, in seconds (beUI's
    /// `CASCADE_STAGGER`).
    pub fn stagger(mut self, secs: f32) -> TextCascade {
        self.stagger = if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            CASCADE_STAGGER
        };
        self
    }

    /// Overrides the exit duration, in seconds (beUI's exit `transition`).
    pub fn duration(mut self, secs: f32) -> TextCascade {
        self.duration = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            CASCADE_EXIT
        };
        self
    }

    /// Overrides the letters' type.
    pub fn font(mut self, font: TextStyle) -> TextCascade {
        self.font = Some(font);
        self
    }

    /// Overrides the letters' colour.
    pub fn color(mut self, color: Color) -> TextCascade {
        self.color = Some(color);
        self
    }
}

/// Renders beUI's text cascade: `TextCascade::new("Install skills")` and a new
/// value drop the old letters upward while the new ones roll in from below,
/// one at a time from the left — beUI's ActionSwapText `cascade` variant with
/// a text-first API. Unchanged characters keep their slot and never re-run.
///
/// ```rust,ignore
/// text_cascade(
///     TextCascade::new(PHRASES[s.phrase]).key("phrase").font(type_::TITLE),
///     &t,
/// )
/// ```
pub fn text_cascade(cfg: TextCascade, t: &BeuiTheme) -> El {
    let font = cfg.font.unwrap_or(type_::BODY);
    let color = cfg.color.unwrap_or(t.text);
    let h = font.line_px();
    let travel = CASCADE_TRAVEL * h;
    let exit = Curve::tween(cfg.duration, EASE_OUT);
    // A letter enters from below (+105 %) and leaves upward (−105 %): the two
    // sides of beUI's cascade variants, on one asymmetric transition.
    let letter_fx = Transition::asymmetric(
        Transition::offset(0.0, travel),
        Transition::offset(0.0, -travel),
    );
    let mut root = row()
        .key(cfg.key.clone())
        .role("text")
        .label(cfg.value.clone())
        .h(h)
        .a11y_hidden();
    for (pos, ch) in cfg.value.chars().enumerate() {
        // A space keeps its slot width without collapsing, as in the swap.
        let shown = if ch == ' ' {
            "\u{a0}".to_string()
        } else {
            ch.to_string()
        };
        let d = pos as f32 * cfg.stagger;
        // beUI keys `${char}-${index}`, so a changed letter (or a bumped
        // animation key) remounts its slot and replays the roll.
        let letter_key = match &cfg.animation_key {
            Some(k) => format!("{}.g.{}.{}.{}", cfg.key, pos, ch, k),
            None => format!("{}.g.{}.{}", cfg.key, pos, ch),
        };
        root = root.child(
            el().key(letter_key.clone())
                .h(h)
                .a11y_hidden()
                .transition(letter_fx)
                .transition_motion(SPRING_SWAP, exit)
                .enter_delay(d)
                .exit_delay(d)
                .child(
                    // The enter side keeps beUI's 3 px glyph blur; the exit
                    // slides sharp (see the module notes).
                    text(shown)
                        .key(format!("{letter_key}.t"))
                        .font(font)
                        .color(color)
                        .transition(Transition::blur(CASCADE_BLUR))
                        .transition_motion(SPRING_SWAP, exit)
                        .enter_delay(d),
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
        replay: u32,
        swapped: bool,
        phrase: usize,
    }

    const PHRASES: [&str; 2] = ["GATE 07", "GATE 14"];

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(text_reveal(
                TextReveal::new("Motion that feels")
                    .key("head")
                    .animation_key(s.replay.to_string()),
                &t,
            ))
            .child(text_reveal(
                TextReveal::new("Hi there")
                    .key("chars")
                    .split(Split::Char)
                    .animation_key(s.replay.to_string()),
                &t,
            ))
            .child(text_reveal(
                TextReveal::new(if s.swapped {
                    "Motion that lands"
                } else {
                    "Motion that feels"
                })
                .key("swap"),
                &t,
            ))
            .child(text_cascade(
                TextCascade::new(PHRASES[s.phrase.min(PHRASES.len() - 1)])
                    .key("code")
                    .stagger(0.05),
                &t,
            ))
            .child(
                row()
                    .gap(8.0)
                    .child(
                        button("Replay", Button::new(), |s: &mut S| s.replay += 1, &t)
                            .key("replay"),
                    )
                    .child(
                        button("Swap", Button::new(), |s: &mut S| s.swapped = true, &t)
                            .key("swap-btn"),
                    )
                    .child(
                        button(
                            "Next",
                            Button::new(),
                            |s: &mut S| s.phrase = (s.phrase + 1) % PHRASES.len(),
                            &t,
                        )
                        .key("next"),
                    ),
            )
    }

    use crate::{Button, button};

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

    fn settled(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        let at_rest = info(rt, key);
        assert!(
            at_rest.blur < 0.01,
            "{key} rests unblurred: {}",
            at_rest.blur
        );
        assert!(
            at_rest.opacity > 0.99,
            "{key} rests fully lit: {}",
            at_rest.opacity
        );
        at_rest
    }

    #[test]
    fn word_mode_lays_out_units_and_reads_the_text() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 240.0), env);
        rt.frame(0.0);

        let root = info(&rt, "head");
        assert_eq!(root.role, "text", "the reveal announces itself as text");
        assert_eq!(
            root.label.as_deref(),
            Some("Motion that feels"),
            "and reads its text"
        );
        // Three word units, one per word of the line — the trailing
        // whitespace of each word rides inside its unit as a no-break space.
        let first = info(&rt, "head.u.Motion\u{a0}.0.0");
        let second = info(&rt, "head.u.that\u{a0}.0.0");
        let third = info(&rt, "head.u.feels.0.0");
        let first_t = settled(&rt, "head.u.Motion\u{a0}.0.0.t");
        settled(&rt, "head.u.that\u{a0}.0.0.t");
        settled(&rt, "head.u.feels.0.0.t");
        // The first paint lands settled: every unit sits on the root's rest
        // line (Rune treats window-open as the resting frame).
        for u in [&first, &second, &third] {
            assert!(
                (u.rect[1] - root.rect[1]).abs() < 0.5,
                "a unit rests on the line: {} vs {}",
                u.rect[1],
                root.rect[1]
            );
        }
        assert!(
            third.rect[0] > second.rect[0] && second.rect[0] > first.rect[0],
            "the units run left to right"
        );
        assert!(first_t.opacity > 0.99, "and the glyphs are fully lit");
    }

    #[test]
    fn replay_rises_with_stagger_and_blur_then_lands() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 240.0), env);
        rt.frame(0.0);
        let rest_y = info(&rt, "head").rect[1];

        press(&mut rt, "replay");
        rt.frame(0.0);
        // A beat in: unit 0 (delay 0) is well into its rise; unit 2 (delay
        // 0.18) has not started and still waits low, blurred, faint.
        for _ in 0..9 {
            rt.frame(1.0 / 60.0);
        }
        let travel = REVEAL_TRAVEL * rune::tok::type_::BODY.line_px();
        let first = info(&rt, "head.u.Motion\u{a0}.0.1");
        let last = info(&rt, "head.u.feels.0.1");
        let first_t = info(&rt, "head.u.Motion\u{a0}.0.1.t");
        let last_t = info(&rt, "head.u.feels.0.1.t");
        assert!(
            last.rect[1] > first.rect[1] + 2.0,
            "the later unit is still below the earlier one: {} vs {}",
            last.rect[1],
            first.rect[1]
        );
        assert!(
            first.rect[1] > rest_y && first.rect[1] < rest_y + 0.6 * travel,
            "the first unit is on its way up from below: {} vs rest {} \
             (travel {})",
            first.rect[1],
            rest_y,
            travel
        );
        assert!(
            (last.rect[1] - (rest_y + travel)).abs() < 1.0,
            "the later unit still waits at its insertion point: {} vs {}",
            last.rect[1],
            rest_y + travel
        );
        assert!(
            last_t.blur > first_t.blur + 0.01,
            "the later unit's glyph is still blurred: {} vs {}",
            last_t.blur,
            first_t.blur
        );
        assert!(
            last_t.opacity < first_t.opacity - 0.05,
            "and still faint: {} vs {}",
            last_t.opacity,
            first_t.opacity
        );

        for _ in 0..90 {
            rt.frame(1.0 / 60.0);
        }
        let done = settled(&rt, "head.u.feels.0.1.t");
        let done_unit = info(&rt, "head.u.feels.0.1");
        assert!(
            (done_unit.rect[1] - rest_y).abs() < 0.5,
            "the last unit lands exactly on the line: {} vs {}",
            done_unit.rect[1],
            rest_y
        );
        assert!(done.opacity > 0.99, "and its glyph is fully lit");
    }

    #[test]
    fn a_text_change_remounts_only_the_changed_units() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 240.0), env);
        rt.frame(0.0);
        let rest_y = info(&rt, "swap").rect[1];

        press(&mut rt, "swap-btn");
        rt.frame(0.0);
        // "Motion that feels" → "Motion that lands": the unchanged words keep
        // their keys and hold still; the changed word remounts and waits at
        // its insertion point below the line.
        let kept = info(&rt, "swap.u.Motion\u{a0}.0");
        let kept_t = info(&rt, "swap.u.Motion\u{a0}.0.t");
        assert!(
            (kept.rect[1] - rest_y).abs() < 0.5,
            "an unchanged word never replays: {} vs {}",
            kept.rect[1],
            rest_y
        );
        assert!(
            kept_t.opacity > 0.99 && kept_t.blur < 0.01,
            "and its glyph never dips"
        );
        let fresh = info(&rt, "swap.u.lands.0");
        let fresh_t = info(&rt, "swap.u.lands.0.t");
        assert!(
            fresh.rect[1] > rest_y + 2.0,
            "the new word waits below its rest: {} vs {}",
            fresh.rect[1],
            rest_y
        );
        assert!(fresh_t.blur > 0.0, "and arrives blurred");

        for _ in 0..120 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            try_info(&rt, "swap.u.feels.0").is_none(),
            "the old word is gone"
        );
        let done_unit = info(&rt, "swap.u.lands.0");
        settled(&rt, "swap.u.lands.0.t");
        assert!(
            (done_unit.rect[1] - rest_y).abs() < 0.5,
            "the new word lands on the line: {} vs {}",
            done_unit.rect[1],
            rest_y
        );
        assert_eq!(
            info(&rt, "swap").label.as_deref(),
            Some("Motion that lands"),
            "and the label reads the new text"
        );
    }

    #[test]
    fn char_mode_spawns_a_unit_per_character_between_word_groups() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 240.0), env);
        rt.frame(0.0);

        // "Hi there" tokenizes into the groups "Hi " and "there", and each
        // character — the trailing space included — is its own unit.
        assert!(
            try_info(&rt, "chars.l.0.g.0").is_some(),
            "the first word group is mounted"
        );
        assert!(
            try_info(&rt, "chars.l.0.g.1").is_some(),
            "the second word group is mounted"
        );
        let units: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("chars.u.") && !k.ends_with(".t"))
            })
            .collect();
        assert_eq!(
            units.len(),
            8,
            "H, i, the space, t, h, e, r, e — eight units: {:?}",
            units.iter().map(|e| e.key.clone()).collect::<Vec<_>>()
        );
        // The repeated "e" keys by its per-line occurrence.
        assert!(
            try_info(&rt, "chars.u.e.0.0").is_some() && try_info(&rt, "chars.u.e.1.0").is_some(),
            "the two e's keep separate slots"
        );
        // The space keeps its width as a no-break unit of its own.
        assert!(
            try_info(&rt, "chars.u.\u{a0}.0.0").is_some(),
            "the space rides its own unit"
        );
    }

    #[test]
    fn cascade_slides_changed_letters_up_with_stagger_and_holds_old_ones() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (360.0, 240.0), env);
        rt.frame(0.0);
        let rest_y = info(&rt, "code").rect[1];

        assert_eq!(
            info(&rt, "code").label.as_deref(),
            Some("GATE 07"),
            "the cascade announces its value"
        );

        press(&mut rt, "next");
        rt.frame(0.0);
        // "GATE 07" → "GATE 14": letters 5 and 6 changed (0 → 1, 7 → 4).
        // The new letters wait below the line; the old ones are held whole at
        // rest during their exit delay.
        let new5 = info(&rt, "code.g.5.1");
        let new6 = info(&rt, "code.g.6.4");
        let kept = info(&rt, "code.g.0.G");
        assert!(
            (kept.rect[1] - rest_y).abs() < 0.5,
            "an unchanged letter holds still"
        );
        assert!(
            new5.rect[1] > rest_y + 2.0 && new6.rect[1] > rest_y + 2.0,
            "the new letters wait below their slots"
        );
        let new6_t = info(&rt, "code.g.6.4.t");
        assert!(new6_t.blur > 0.0, "the incoming glyph arrives blurred");
        if let Some(old6) = try_info(&rt, "code.g.6.7") {
            assert!(old6.exiting, "the outgoing letter is playing its exit");
            assert!(
                (old6.rect[1] - rest_y).abs() < 0.5,
                "and it is held whole at rest during its exit delay"
            );
        }

        // A third of a second in: letter 5 (delay 0.25) is further along its
        // roll than letter 6 (delay 0.30).
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
        let mid5 = info(&rt, "code.g.5.1");
        let mid6 = info(&rt, "code.g.6.4");
        assert!(
            mid5.rect[1] < mid6.rect[1] - 1.0,
            "the left letter leads the roll: {} vs {}",
            mid5.rect[1],
            mid6.rect[1]
        );

        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            try_info(&rt, "code.g.6.7").is_none(),
            "the outgoing letter is gone once its exit lands"
        );
        let done6 = info(&rt, "code.g.6.4");
        settled(&rt, "code.g.6.4.t");
        assert!(
            (done6.rect[1] - rest_y).abs() < 0.5,
            "the incoming letter rests in its slot: {} vs {}",
            done6.rect[1],
            rest_y
        );
        assert_eq!(
            info(&rt, "code").label.as_deref(),
            Some("GATE 14"),
            "and the label reads the new phrase"
        );
    }
}
