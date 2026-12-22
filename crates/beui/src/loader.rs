//! The beUI `Loader`, ported from React + Motion to a Rune element builder.
//!
//! beUI ships seventeen loader variants driven by Motion keyframes. This port
//! covers the eight that map onto Tier 1 looping primitives — spinner, dots,
//! bars, dot-matrix, comet, helix, newton and dither. The rest (the ASCII
//! glyph cyclers, morph, scramble, percent) step through discrete states on a
//! timer, and metaballs needs an SVG goo filter, so they wait for Tier 3/4
//! capabilities.
//!
//! Everything scales from one `size` knob, exactly like beUI: elements get
//! their geometry from `size`, and the translate-based choreographies (dots,
//! helix, newton) are authored in a fixed 32 pt design space and scaled by
//! `size / 32`, so the bounce amplitude stays proportional at any size. The
//! `speed` knob stretches the cycle: each loop's `LoopSpec.period` and
//! stagger delay are multiplied by it at build time, since Rune samples a
//! repeating sequence's authored beats against the spec period.
//!
//! Two deliberate deviations, both recorded here: beUI draws the spinner arc
//! with round line caps, while Rune dashes borders with butt ends; and beUI's
//! bars grow with `scaleY`, while Rune beats scale uniformly — so bars use
//! `El::origin(0.5, 1.0)` to stay anchored at their bottom edge and their
//! width pulses with their height. Under Reduce Motion beUI swaps every
//! transform for a calm opacity pulse; Rune instead holds non-essential loops
//! at their calm first pose and keeps essential ones running — the spinner
//! and comet are marked essential (they read as stalled when frozen), the
//! rest hold still.

use rune::{Beat, Color, El, LoopSpec, Sequence, col, el, row};

use crate::theme::BeuiTheme;

/// Which animation to render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoaderVariant {
    /// A quarter arc riding a faint track ring, turning linearly — the default.
    #[default]
    Spinner,
    /// Three dots bouncing upward in a stagger.
    Dots,
    /// Four bars growing from their bottom edge.
    Bars,
    /// A 3×3 grid of cells lighting in a diagonal wave.
    DotMatrix,
    /// A bright head dragging a fading trail around a circle.
    Comet,
    /// Two counter-swapping dot columns weaving down the loader.
    Helix,
    /// Five touching balls; the end balls swing out and back like a cradle.
    Newton,
    /// A 4×4 Bayer-ordered shimmer of square cells.
    Dither,
}

/// Design space the translate-based choreographies are authored in; the
/// rendered subtree is scaled by `size / DESIGN` so travel stays proportional.
const DESIGN: f32 = 32.0;

/// Knobs for [`loader`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Loader {
    variant: LoaderVariant,
    size: f32,
    speed: f64,
    color: Option<Color>,
    label: String,
}

impl Default for Loader {
    fn default() -> Self {
        Loader {
            variant: LoaderVariant::Spinner,
            size: 32.0,
            speed: 1.0,
            color: None,
            label: "Loading".into(),
        }
    }
}

impl Loader {
    /// A default-size spinner in the theme's foreground colour.
    pub fn new() -> Loader {
        Loader::default()
    }

    /// Sets which animation to render.
    pub fn variant(mut self, variant: LoaderVariant) -> Loader {
        self.variant = variant;
        self
    }

    /// Sets the base square size in points; everything scales from it.
    pub fn size(mut self, size: f32) -> Loader {
        self.size = size;
        self
    }

    /// Sets the seconds per animation cycle.
    pub fn speed(mut self, speed: f64) -> Loader {
        self.speed = speed;
        self
    }

    /// Overrides the paint colour; unset, beUI's `currentColor` — the theme's
    /// foreground text colour.
    pub fn color(mut self, color: Color) -> Loader {
        self.color = Some(color);
        self
    }

    /// Sets the accessible label announced for the status role.
    pub fn label(mut self, label: impl Into<String>) -> Loader {
        self.label = label.into();
        self
    }
}

// Choreographies authored in the 32 pt design space at speed 1.0. Rune beats
// are static slices with absolute second times, so speed and the per-item
// stagger are applied afterwards by scaling the loop spec's period and delay.

/// Dots: bounce up a third of the design size while brightening.
const DOT_BEATS: &[Beat] = &[
    Beat::new(0.0).opacity(0.5),
    Beat::new(0.5).opacity(1.0).translate(0.0, -9.6),
    Beat::new(1.0).opacity(0.5),
];

/// Bars: grow from the bottom edge (the element's origin pins it there).
const BAR_BEATS: &[Beat] = &[
    Beat::new(0.0).scale(0.3),
    Beat::new(0.5).scale(1.0),
    Beat::new(1.0).scale(0.3),
];

/// Dot-matrix cells: brighten and swell in a diagonal wave.
const MATRIX_BEATS: &[Beat] = &[
    Beat::new(0.0).opacity(0.2).scale(0.7),
    Beat::new(0.5).opacity(1.0).scale(1.0),
    Beat::new(1.0).opacity(0.2).scale(0.7),
];

/// Helix, right-leaning strand: sweeps across while shrinking and dimming.
const HELIX_A_BEATS: &[Beat] = &[
    Beat::new(0.0).translate(10.24, 0.0),
    Beat::new(0.5)
        .opacity(0.45)
        .scale(0.5)
        .translate(-10.24, 0.0),
    Beat::new(1.0).opacity(1.0).translate(10.24, 0.0),
];

/// Helix, left-leaning strand: the mirror image, half a cycle out of phase.
const HELIX_B_BEATS: &[Beat] = &[
    Beat::new(0.0)
        .opacity(0.45)
        .scale(0.5)
        .translate(-10.24, 0.0),
    Beat::new(0.5).opacity(1.0).translate(10.24, 0.0),
    Beat::new(1.0)
        .opacity(0.45)
        .scale(0.5)
        .translate(-10.24, 0.0),
];

/// Newton, left ball: swings out and back on the first half, then rests.
const NEWTON_LEFT_BEATS: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.28).translate(-7.04, 0.0),
    Beat::new(0.5),
    Beat::new(1.0),
];

/// Newton, right ball: rests until mid-cycle, takes the impact, swings out.
const NEWTON_RIGHT_BEATS: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.5),
    Beat::new(0.78).translate(7.04, 0.0),
    Beat::new(1.0),
];

/// Dither cells: the Bayer shimmer, opacity only.
const DITHER_BEATS: &[Beat] = &[
    Beat::new(0.0).opacity(0.1),
    Beat::new(0.5).opacity(1.0),
    Beat::new(1.0).opacity(0.1),
];

/// Ordered Bayer 4×4 matrix — the classic dithering threshold pattern. Cells
/// light in this order, so the fill shimmers like a dissolving halftone.
const BAYER_4: [f32; 16] = [
    0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
];

/// Builds a repeating loop from an authored 1× beat table, stretching its
/// period to `speed` and offsetting its start by `stagger * speed`.
fn loop_spec(beats: &'static [Beat], speed: f64, stagger: f64) -> LoopSpec {
    let mut spec = LoopSpec::sequence(Sequence::new(beats).repeating());
    spec.period = (spec.period * speed).max(0.05);
    spec.delay = (stagger * speed).max(0.0);
    spec
}

/// Renders a beUI loader: a `status`-roled indicator painting itself in the
/// foreground colour (or the `.color()` override), scaling from `size` and
/// cycling every `speed` seconds:
///
/// ```rust,ignore
/// loader(Loader::new().variant(LoaderVariant::Dots).size(24.0), &t)
/// ```
pub fn loader(cfg: Loader, t: &BeuiTheme) -> El {
    let color = cfg.color.unwrap_or(t.text);
    let inner = match cfg.variant {
        LoaderVariant::Spinner => spinner(cfg.size, cfg.speed, color),
        LoaderVariant::Dots => dots(cfg.size, cfg.speed, color),
        LoaderVariant::Bars => bars(cfg.size, cfg.speed, color),
        LoaderVariant::DotMatrix => dot_matrix(cfg.size, cfg.speed, color),
        LoaderVariant::Comet => comet(cfg.size, cfg.speed, color),
        LoaderVariant::Helix => helix(cfg.size, cfg.speed, color),
        LoaderVariant::Newton => newton(cfg.size, cfg.speed, color),
        LoaderVariant::Dither => dither(cfg.size, cfg.speed, color),
    };
    row()
        .key("loader")
        .role("status")
        .label(cfg.label)
        .child(inner)
}

/// The quarter-arc spinner: a faint full track ring under an arc that turns
/// linearly, both drawn as borders on the same circle.
fn spinner(size: f32, speed: f64, color: Color) -> El {
    let stroke = (size * 0.09).max(2.0);
    let r = (size - stroke) / 2.0;
    let circumference = core::f32::consts::TAU * r;
    let arc = el()
        .key("loader-arc")
        .absolute(0.0, 0.0)
        .size(size, size)
        .radius(size / 2.0)
        .border(stroke, color)
        .border_dash(circumference / 4.0, circumference * 3.0 / 4.0)
        .looping(LoopSpec::rotation(speed).essential(true));
    row()
        .key("loader-spinner")
        .size(size, size)
        .child(
            el().key("loader-track")
                .absolute(0.0, 0.0)
                .size(size, size)
                .radius(size / 2.0)
                .border(stroke, color.alpha(0.2)),
        )
        .child(arc)
}

/// The bouncing dots, authored in the design space and scaled to size.
fn dots(size: f32, speed: f64, color: Color) -> El {
    let dot = DESIGN * 0.24;
    let design = row().gap(DESIGN * 0.14).children((0..3).map(|i| {
        el().key(format!("loader-dot-{i}"))
            .size(dot, dot)
            .radius(dot / 2.0)
            .fill(color)
            .looping(loop_spec(DOT_BEATS, speed, f64::from(i) * 0.16))
    }));
    scale_to(design, size, size * 0.24, "loader-dots")
}

/// The bottom-anchored bars, sized directly (their beats are pure ratios).
fn bars(size: f32, speed: f64, color: Color) -> El {
    let bar = size * 0.16;
    row()
        .key("loader-bars")
        .h(size)
        .gap(size * 0.1)
        .center_y()
        .children((0..4).map(|i| {
            el().key(format!("loader-bar-{i}"))
                .size(bar, size)
                .radius(bar / 2.0)
                .fill(color)
                .origin(0.5, 1.0)
                .looping(loop_spec(BAR_BEATS, speed, f64::from(i) * 0.12))
        }))
}

/// The 3×3 diagonal wave, sized directly (its beats are pure ratios).
fn dot_matrix(size: f32, speed: f64, color: Color) -> El {
    let gap = size * 0.14;
    let dot = (size - gap * 2.0) / 3.0;
    col()
        .key("loader-matrix")
        .gap(gap)
        .children((0..3).map(|y| {
            row()
                .key(format!("loader-matrix-row-{y}"))
                .gap(gap)
                .children((0..3).map(move |x| {
                    el().key(format!("loader-matrix-{x}-{y}"))
                        .size(dot, dot)
                        .radius(dot / 2.0)
                        .fill(color)
                        .looping(loop_spec(MATRIX_BEATS, speed, f64::from(x + y) / 4.0))
                }))
        }))
}

/// The comet: a head dot dragging five fading trail dots, the whole ring
/// turning linearly.
fn comet(size: f32, speed: f64, color: Color) -> El {
    let head = size * 0.2;
    let r = size / 2.0 - head / 2.0;
    row()
        .key("loader-comet")
        .size(size, size)
        .children((0..6u32).map(|i| {
            // Each trail dot sits i×15° counterclockwise behind the head.
            let fi = i as f32;
            let a = -(f64::from(i)) * core::f64::consts::PI / 12.0;
            let sz = head * (1.0 - fi * 0.13);
            let (sin, cos) = (a.sin() as f32, a.cos() as f32);
            el().key(format!("loader-comet-{i}"))
                .absolute(
                    size / 2.0 - sz / 2.0 + sin * r,
                    size / 2.0 - sz / 2.0 - cos * r,
                )
                .size(sz, sz)
                .radius(sz / 2.0)
                .opacity(1.0 - fi * 0.16)
                .fill(color)
        }))
        .looping(LoopSpec::rotation(speed).essential(true))
}

/// The helix: seven rows, each carrying two counter-swapping dots, authored
/// in the design space and scaled to size.
fn helix(size: f32, speed: f64, color: Color) -> El {
    let dot = DESIGN * 0.14;
    let spacing = (DESIGN - dot) / 6.0;
    let design = col().gap(spacing - dot).children((0..7).map(|r| {
        row()
            .key(format!("loader-helix-row-{r}"))
            .w(DESIGN)
            .h(dot)
            .child(
                el().key(format!("loader-helix-{r}-a"))
                    .absolute((DESIGN - dot) / 2.0, 0.0)
                    .size(dot, dot)
                    .radius(dot / 2.0)
                    .fill(color)
                    .looping(loop_spec(HELIX_A_BEATS, speed, f64::from(r) / 7.0)),
            )
            .child(
                el().key(format!("loader-helix-{r}-b"))
                    .absolute((DESIGN - dot) / 2.0, 0.0)
                    .size(dot, dot)
                    .radius(dot / 2.0)
                    .fill(color)
                    .looping(loop_spec(HELIX_B_BEATS, speed, f64::from(r) / 7.0)),
            )
    }));
    scale_to(design, size, size, "loader-helix")
}

/// Newton's cradle: five touching balls, the ends swinging out and back,
/// authored in the design space and scaled to size.
fn newton(size: f32, speed: f64, color: Color) -> El {
    let ball = DESIGN * 0.2;
    let design = row().children((0..5).map(|i| {
        let mut ball_el = el()
            .key(format!("loader-newton-{i}"))
            .size(ball, ball)
            .radius(ball / 2.0)
            .fill(color);
        ball_el = match i {
            0 => ball_el.looping(loop_spec(NEWTON_LEFT_BEATS, speed, 0.0)),
            4 => ball_el.looping(loop_spec(NEWTON_RIGHT_BEATS, speed, 0.0)),
            _ => ball_el,
        };
        ball_el
    }));
    scale_to(design, size, size * 0.2, "loader-newton")
}

/// The Bayer dither: sixteen square cells lighting in threshold order, sized
/// directly (its beats are opacity-only).
fn dither(size: f32, speed: f64, color: Color) -> El {
    let gap = (size * 0.05).max(1.0);
    let cell = (size - gap * 3.0) / 4.0;
    col()
        .key("loader-dither")
        .gap(gap)
        .children((0..4).map(|y| {
            row()
                .key(format!("loader-dither-row-{y}"))
                .gap(gap)
                .children((0..4).map(move |x| {
                    let idx = y * 4 + x;
                    el().key(format!("loader-dither-{idx}"))
                        .size(cell, cell)
                        .fill(color)
                        .looping(loop_spec(
                            DITHER_BEATS,
                            speed,
                            f64::from(BAYER_4[idx]) / 16.0,
                        ))
                }))
        }))
}

/// Centers a fixed-design subtree in a `w × h` box and draws it scaled by
/// `size / DESIGN`, so point-based beat travel stays proportional to `size`.
fn scale_to(design: El, w: f32, h: f32, key: &str) -> El {
    col()
        .key(key)
        .size(w, h)
        .center()
        .child(design.scale(w / DESIGN))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime};

    use super::*;

    #[derive(Default)]
    struct S;

    /// Dots at the default size beside a 48 pt spinner, for mount/scale checks.
    fn view_pair(_: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(loader(Loader::new().variant(LoaderVariant::Dots), &t))
            .child(loader(Loader::new().size(48.0), &t))
    }

    /// Dots at speed 1×.
    fn view_dots_1x(_: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(loader(Loader::new().variant(LoaderVariant::Dots), &t))
    }

    /// Dots at speed 2× — the same choreography, stretched.
    fn view_dots_2x(_: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col().w_full().h_full().center().fill(t.bg).child(loader(
            Loader::new().variant(LoaderVariant::Dots).speed(2.0),
            &t,
        ))
    }

    /// The default spinner.
    fn view_spinner(_: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .fill(t.bg)
            .child(loader(Loader::new(), &t))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
            .rect
    }

    fn dot_y(rt: &Runtime<S>) -> f32 {
        rect(rt, "loader-dot-0")[1]
    }

    #[test]
    fn the_variants_mount_scaled_from_the_size_knob_and_label_the_status() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_pair, (320.0, 240.0), env);
        rt.frame(0.0);

        // The status role announces itself to assistive technology.
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("Loading"), "status label exposed: {tree}");

        // Dots: the wrapper hugs beUI's natural box — one size wide, one dot tall.
        let dots_box = rect(&rt, "loader-dots");
        assert!(
            (dots_box[2] - 32.0).abs() < 0.5 && (dots_box[3] - 7.68).abs() < 0.5,
            "dots wrapper is 1.0×0.24 of size: {dots_box:?}"
        );
        let dot = rect(&rt, "loader-dot-0");
        assert!(
            (dot[2] - 7.68).abs() < 0.2 && (dot[3] - 7.68).abs() < 0.2,
            "dots scale from the size knob: {dot:?}"
        );

        // Spinner: the track and the arc share the full 48 pt circle.
        for key in ["loader-spinner", "loader-track", "loader-arc"] {
            let box_ = rect(&rt, key);
            assert!(
                (box_[2] - 48.0).abs() < 0.5 && (box_[3] - 48.0).abs() < 0.5,
                "{key} fills its size square: {box_:?}"
            );
        }
    }

    #[test]
    fn the_dots_bounce_up_and_land_back_every_cycle() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_dots_1x, (160.0, 120.0), env);
        rt.frame(0.0);
        let rest = dot_y(&rt);

        // At half the cycle the first dot rides its apex, 9.6 pt above rest.
        for _ in 0..60 {
            rt.frame(1.0 / 120.0);
        }
        let apex = dot_y(&rt);
        assert!(
            apex < rest - 6.0,
            "the dot travels up mid-cycle: {rest} → {apex}"
        );
        assert!(rt.animating, "a repeating loader keeps the frame clock hot");

        // At the full cycle it lands back where it started.
        for _ in 0..60 {
            rt.frame(1.0 / 120.0);
        }
        let landed = dot_y(&rt);
        assert!(
            (landed - rest).abs() < 1.0,
            "the cycle wraps back to rest: {rest} → {landed}"
        );
    }

    #[test]
    fn speed_stretches_the_choreography() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut slow = Runtime::new(S::default(), view_dots_1x, (160.0, 120.0), env);
        let mut fast = Runtime::new(S::default(), view_dots_2x, (160.0, 120.0), env);
        slow.frame(0.0);
        fast.frame(0.0);

        // Half a second in: the 1× dot sits at its apex, the 2× dot halfway up.
        for _ in 0..60 {
            slow.frame(1.0 / 120.0);
            fast.frame(1.0 / 120.0);
        }
        let slow_mid = dot_y(&slow);
        let fast_mid = dot_y(&fast);
        assert!(
            fast_mid - slow_mid > 2.0,
            "2× lags 1× at the same instant: slow {slow_mid} vs fast {fast_mid}"
        );

        // A full second in: 1× has landed, 2× only now reaches its apex.
        for _ in 0..60 {
            slow.frame(1.0 / 120.0);
            fast.frame(1.0 / 120.0);
        }
        let slow_end = dot_y(&slow);
        let fast_end = dot_y(&fast);
        assert!(
            slow_end - fast_end > 6.0,
            "the 2× apex lands one stretch later: slow {slow_end} vs fast {fast_end}"
        );
    }

    #[test]
    fn the_spinner_turns_continuously() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_spinner, (160.0, 120.0), env);
        rt.frame(0.0);
        let r0 = rt
            .presented_pose("loader-arc")
            .expect("the arc is mounted")
            .rotation();

        // A quarter cycle later the arc has swept a quarter turn.
        for _ in 0..30 {
            rt.frame(1.0 / 120.0);
        }
        let r1 = rt.presented_pose("loader-arc").unwrap().rotation();
        assert!(
            (r1 - r0).abs() > 0.5,
            "the arc turns with the loop: {r0} → {r1}"
        );
        for _ in 0..30 {
            rt.frame(1.0 / 120.0);
        }
        let r2 = rt.presented_pose("loader-arc").unwrap().rotation();
        assert!(
            (r2 - r1).abs() > 0.5 && (r2 - r1).abs() < (r1 - r0).abs() + 0.5,
            "the turn carries on linearly: {r1} → {r2}"
        );
        assert!(rt.animating, "the essential spinner never rests");
    }
}
