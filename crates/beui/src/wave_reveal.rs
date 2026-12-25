//! The beUI `Wave Reveal` section (beui.dev's motion/wave-reveal page),
//! ported from React + Motion to Rune element builders.
//!
//! beUI ships one component here: a two-screen transition where a coloured
//! wave leaves the pressed button, sweeps across the card and carries the
//! next screen in behind it, its colour lingering on the edges. The ROADMAP
//! guessed "per-element stagger + spring" before the source was read; the
//! real thing is a full-screen swap with a moving elliptical front — and the
//! honest split this port draws is: the transition's structure and clock map
//! onto Tier-2 lanes driven from a caller-owned [`WaveRevealState`] (the
//! caller-clock pattern the split-flap board and the marquee established),
//! while the wave's exotic layers are Tier-4 custom rendering and stay
//! deferred.
//!
//! What maps: the clock itself — beUI's run is gather (0.42 s), travel
//! (cubic-bezier(0.3, 0.1, 0.3, 1) over `duration`, default 1.6 s) and linger
//! (0.9 s), and every overlay's alpha is an analytic curve of that one clock,
//! which [`WaveRevealState::tick`] evaluates per frame and publishes through
//! [`Live`] opacity bindings (a latest-wins publication that never rebuilds
//! the view). The gather pull maps to [`El::live_scale`] anchored at the
//! source: the stage dips to beUI's `PULL` 0.962 on the same
//! `cubic-bezier(0.16, 1, 0.3, 1)` ease, then a hand-integrated SPRING_PRESS
//! spring (stiffness 500 / damping 30 / mass 0.6, semi-implicit Euler on the
//! frame dt) carries it back with beUI's slight overshoot. The colour front
//! maps to a band element that rides [`El::live_offset`] — the strip carries
//! its own static [`El::mask_fade_y`] / `mask_fade_x` fade and a
//! [`El::linear_gradient`] palette fill, so the moving strip reads as the
//! front sweeping while the masks stay builder-static (Rune's masks are
//! builder properties; a moving mask is not a Tier-2 lane). The bright core
//! rides the same offset on its own thinner strip. The edge glow maps to an
//! inset frame with [`El::conic_gradient`] over the palette whose start angle
//! rides [`El::live_conic_angle`] (beUI's drifting rim), soft-clipped to the
//! edges. The centre type keeps its curved front the honest way: a growing
//! disc ([`El::radial_gradient`] palette rings, alpha gone before the box
//! edge) scaled from the source by [`El::live_scale`]. The gather glow is a
//! blurred disc at the source with beUI's exact alpha and scale curves. The
//! screens themselves crossfade across the middle of the travel — beUI
//! reveals the incoming screen through a moving ellipse mask, and the h_frac
//! probe (a presented box shrinks without clipping its descendants) says
//! Rune's Tier-2 lanes have no moving clip, so the band carries the wave read
//! and the screens dissolve behind it. Reduced motion is beUI's own fallback
//! verbatim: a 0.2 s linear crossfade, no wave overlay.
//!
//! Deferred to Tier 4 custom rendering with notes: the SVG lens displacement
//! (the swell that bends the screen under the front — a canvas-generated
//! displacement map through `feDisplacementMap`), the slow noise ripple that
//! makes the crest undulate, the canvas particle layer (26 gathering dots and
//! 44 sparks thrown off the crest), the masked [`El::backdrop_blur`] under
//! the front, the uneven conic rim lumps and the mask-composite hairline, the
//! palette flow along the front (beUI shifts its gradient stops with time),
//! and the moving-ellipse screen masks themselves. Also deferred:
//! `sourceRef` (beUI resolves the pressed button's centre — the port takes a
//! normalized source point and resolves it against the measured box) and
//! `onRevealComplete` (returned as [`WaveRevealState::take_settled`], a
//! once-per-run edge the caller's poll can read).

use std::sync::{Arc, Mutex, PoisonError};

use rune::{Color, El, Live, Tx, el, hex};

/// Shape of the wave front (beUI's `type` prop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaveType {
    /// A wide arc that travels up the card (default).
    #[default]
    Vertical,
    /// A tall arc that travels sideways.
    Horizontal,
    /// A ring growing from the source point.
    Center,
}

/// beUI's default palette (amber, sky, pink, peach, cyan).
pub const DEFAULT_COLORS: [&str; 5] = ["#ffc915", "#7ec4ff", "#eb64a0", "#ffb07a", "#7fd9ee"];

// beUI's run constants, kept verbatim.
/// Anticipation: the screen pulls toward the source and gathers light there.
const GATHER_S: f64 = 0.42;
/// How long the edge glow stays after the front has left, fading out.
const LINGER_S: f64 = 0.9;
/// The reduced-motion crossfade length.
const REDUCED_S: f64 = 0.2;
/// How far the screen pulls in toward the source while it gathers.
const PULL: f32 = 0.962;
/// Colour reaching ahead of the front, in px.
const LEAD: f32 = 110.0;
/// Colour trailing behind the front, in px.
const TAIL: f32 = 280.0;
/// Extra travel past the farthest corner so the colour fully leaves.
const OVERSHOOT: f32 = 140.0;
/// Width of the glow the wave leaves on the edges, in px.
const RIM: f32 = 18.0;
/// Backdrop blur under the front, in px.
const BLUR: f32 = 8.0;
/// The gather glow's diameter (beUI's `size-28`), in px.
const GATHER_SIZE: f32 = 112.0;

// The front leaves briskly and eases as it reaches the far edge (beUI's
// WAVE_EASE; its comment: EASE_OUT reaches the edge too soon for a sweep this
// long, EASE_IN_OUT stalls at the start).
const WAVE_EASE: rune::Easing = rune::Easing::cubic(0.3, 0.1, 0.3, 1.0);
// The screen's pull ease (beUI's EASE_OUT token).
const PULL_EASE: rune::Easing = rune::Easing::cubic(0.16, 1.0, 0.3, 1.0);
// beUI's SPRING_PRESS (the pull's spring-back): stiffness 500, damping 30,
// mass 0.6.
const SPRING_K: f32 = 500.0;
const SPRING_C: f32 = 30.0;
const SPRING_M: f32 = 0.6;

fn smooth(edge0: f64, edge1: f64, value: f64) -> f64 {
    if edge1 <= edge0 {
        return if value >= edge1 { 1.0 } else { 0.0 };
    }
    let x = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Where the run stands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Settled on `shown`.
    Idle,
    /// A wave is running toward `target`.
    Run { target: bool },
}

/// The measured stage facts the layout handler writes and the poll reads.
#[derive(Debug, Default, Clone, Copy)]
struct StageShared {
    size: [f32; 2],
}

/// The caller-owned wave reveal: beUI's component state plus the run clock.
/// Hold it in your state, call [`WaveRevealState::set`] when the caller's
/// `revealed` bool flips, call [`WaveRevealState::tick`] from the poll every
/// frame, and hand the state to [`wave_reveal`] in the view. The overlays
/// publish through [`Live`] bindings, so a running wave never rebuilds the
/// view.
///
/// ```
/// # use beui::{WaveRevealState, wave_reveal};
/// # use rune::{Cx, El, Tx, col, text};
/// struct S {
///     wave: WaveRevealState,
///     revealed: bool,
/// }
///
/// fn view(s: &S, _: &mut Cx<S>) -> El {
///     wave_reveal(
///         &s.wave,
///         col().child(text("First screen")),
///         col().child(text("Second screen")),
///     )
/// }
///
/// fn flip(s: &mut S) {
///     s.revealed = !s.revealed;
///     s.wave.set(s.revealed);
/// }
///
/// fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
///     s.wave.tick(now, tx);
///     false // the wave moves live values; no view rebuild is needed
/// }
/// ```
#[derive(Clone, Debug)]
pub struct WaveRevealState {
    key: String,
    wave_type: WaveType,
    duration: f32,
    source: [f32; 2],
    colors: Vec<Color>,
    reduce_motion: bool,

    shared: Arc<Mutex<StageShared>>,
    // Screen lanes.
    out_opacity: Live<f32>,
    in_opacity: Live<f32>,
    // The gather pull on the whole stage.
    stage_scale: Live<f32>,
    // Wave overlay lanes.
    band_offset: Live<[f32; 2]>,
    band_opacity: Live<f32>,
    blur_offset: Live<[f32; 2]>,
    blur_opacity: Live<f32>,
    core_offset: Live<[f32; 2]>,
    core_opacity: Live<f32>,
    rim_opacity: Live<f32>,
    disc_scale: Live<f32>,
    disc_opacity: Live<f32>,
    gather_offset: Live<[f32; 2]>,
    gather_opacity: Live<f32>,
    gather_scale: Live<f32>,

    // Clock.
    shown: bool,
    last_revealed: bool,
    phase: Phase,
    t: f64,
    last_now: Option<f64>,
    // The pull's spring-back state (position around 1.0 and velocity).
    pull_p: f32,
    pull_v: f32,
    /// Set when a run finishes, consumed by [`WaveRevealState::take_settled`].
    settled: Option<bool>,
}

impl Default for WaveRevealState {
    fn default() -> Self {
        Self::new()
    }
}

impl WaveRevealState {
    /// A reveal of beUI's defaults: vertical wave, 1.6 s travel from the
    /// bottom edge, the five default colours, wave overlays on. Nothing moves
    /// until [`WaveRevealState::set`] flips the target.
    pub fn new() -> WaveRevealState {
        let colors: Vec<Color> = DEFAULT_COLORS
            .iter()
            .map(|c| hex(c).unwrap_or_else(|| panic!("invalid default colour: {c}")))
            .collect();
        WaveRevealState {
            key: "wave".into(),
            wave_type: WaveType::Vertical,
            duration: 1.6,
            source: [0.5, 1.0],
            colors,
            reduce_motion: false,
            shared: Arc::new(Mutex::new(StageShared::default())),
            out_opacity: Live::new(1.0),
            in_opacity: Live::new(0.0),
            stage_scale: Live::new(1.0),
            band_offset: Live::new([0.0, 0.0]),
            band_opacity: Live::new(0.0),
            blur_offset: Live::new([0.0, 0.0]),
            blur_opacity: Live::new(0.0),
            core_offset: Live::new([0.0, 0.0]),
            core_opacity: Live::new(0.0),
            rim_opacity: Live::new(0.0),
            disc_scale: Live::new(0.0),
            disc_opacity: Live::new(0.0),
            gather_offset: Live::new([0.0, 0.0]),
            gather_opacity: Live::new(0.0),
            gather_scale: Live::new(0.55),
            shown: false,
            last_revealed: false,
            phase: Phase::Idle,
            t: 0.0,
            last_now: None,
            pull_p: 1.0,
            pull_v: 0.0,
            settled: None,
        }
    }

    /// The reveal's element key.
    pub fn key(mut self, key: impl Into<String>) -> WaveRevealState {
        self.key = key.into();
        self
    }

    /// Shape of the wave front. Default: [`WaveType::Vertical`].
    pub fn wave_type(mut self, wave_type: WaveType) -> WaveRevealState {
        self.wave_type = wave_type;
        self
    }

    /// Seconds the wave takes to cross the screen; the gather before it and
    /// the fading edge glow after it add about 1.3 s. Default: 1.6.
    pub fn duration(mut self, secs: f32) -> WaveRevealState {
        self.duration = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            1.6
        };
        self
    }

    /// Where the wave leaves from, as a fraction of the box (`[0.5, 1.0]` is
    /// the bottom edge's centre). Defaults follow beUI's own: bottom edge for
    /// a vertical wave, left edge for a horizontal one, the centre for a
    /// ring. beUI resolves a pressed button's centre here.
    pub fn source(mut self, fraction: [f32; 2]) -> WaveRevealState {
        let clamp = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.5
            }
        };
        self.source = [clamp(fraction[0]), clamp(fraction[1])];
        self
    }

    /// Colours of the wave and the glow it leaves on the edges. Default:
    /// beUI's amber / sky / pink / peach / cyan palette.
    pub fn colors(mut self, colors: impl IntoIterator<Item = Color>) -> WaveRevealState {
        let list: Vec<Color> = colors.into_iter().collect();
        if !list.is_empty() {
            self.colors = list;
        }
        self
    }

    /// Replace the wave with beUI's reduced-motion fallback: a 0.2 s linear
    /// crossfade, no wave overlay. Wire the system flag from your shell.
    pub fn reduce_motion(mut self, yes: bool) -> WaveRevealState {
        self.reduce_motion = yes;
        self
    }

    /// Whether a run is in flight.
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Run { .. })
    }

    /// The screen the reveal settled on (only meaningful when idle).
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Flips the reveal target. Call from a handler when the caller's
    /// `revealed` bool changes; the next [`WaveRevealState::tick`] starts the
    /// run (or, mid-run, restarts toward the new target the way beUI's run
    /// id does).
    pub fn set(&mut self, revealed: bool) {
        self.last_revealed = revealed;
        if revealed != self.shown {
            self.phase = Phase::Run { target: revealed };
            self.t = 0.0;
            self.last_now = None;
            self.pull_p = 1.0;
            self.pull_v = 0.0;
        }
    }

    /// Takes beUI's `onRevealComplete`: the `revealed` value the last
    /// finished wave carried in, once per run.
    pub fn take_settled(&mut self) -> Option<bool> {
        self.settled.take()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StageShared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The measured stage size, once layout has reported it.
    pub fn stage_size(&self) -> [f32; 2] {
        self.lock().size
    }

    /// Advances the run to the runtime clock and publishes every overlay
    /// lane. Call it from the poll every frame; the return says whether any
    /// lane moved (it always returns false for the caller's rebuild flag —
    /// the wave rides [`Live`] publications and never rebuilds the view).
    pub fn tick(&mut self, now: f64, _tx: &mut Tx) -> bool {
        let dt = self.last_now.map_or(0.0, |t| (now - t).max(0.0));
        self.last_now = Some(now);
        let duration = f64::from(self.duration);
        let reduce = self.reduce_motion;

        let mut any = false;
        match self.phase {
            Phase::Idle => {
                // Rest lanes: the settled screen full, the other dark, every
                // overlay dark, the pull at rest.
                any |= self.out_opacity.set(if self.shown { 0.0 } else { 1.0 });
                any |= self.in_opacity.set(if self.shown { 1.0 } else { 0.0 });
                any |= self.stage_scale.set(1.0);
                any |= self.band_opacity.set(0.0);
                any |= self.blur_opacity.set(0.0);
                any |= self.core_opacity.set(0.0);
                any |= self.rim_opacity.set(0.0);
                any |= self.disc_opacity.set(0.0);
                any |= self.disc_scale.set(0.0);
                any |= self.gather_opacity.set(0.0);
                any |= self.gather_scale.set(0.55);
            }
            Phase::Run { target } => {
                self.t += dt;
                let t = self.t;
                if reduce {
                    // beUI's reduced path: a 0.2 s linear crossfade, no wave.
                    let k = (t / REDUCED_S).clamp(0.0, 1.0) as f32;
                    any |= self.out_opacity.set(if target { 1.0 - k } else { k });
                    any |= self.in_opacity.set(if target { k } else { 1.0 - k });
                    any |= self.band_opacity.set(0.0);
                    any |= self.blur_opacity.set(0.0);
                    any |= self.core_opacity.set(0.0);
                    any |= self.rim_opacity.set(0.0);
                    any |= self.disc_opacity.set(0.0);
                    any |= self.gather_opacity.set(0.0);
                    if t >= REDUCED_S {
                        self.finish(target);
                    }
                    return any;
                }

                let released = smooth(GATHER_S, GATHER_S + 0.14, t);
                let progress = ((t - GATHER_S) / duration).clamp(0.0, 1.0);
                let front = WAVE_EASE.eval(progress as f32) as f64;
                let band_opacity = (released * (1.0 - smooth(0.62, 1.0, progress))) as f32;
                let rim_opacity = released * (1.0 - smooth(0.0, LINGER_S, t - GATHER_S - duration));
                let gather_opacity =
                    0.55 * smooth(0.0, GATHER_S, t) * (1.0 - smooth(GATHER_S, GATHER_S + 0.3, t));
                let gather_scale = 0.55 + 0.45 * smooth(0.0, GATHER_S, t);

                // The gather pull: ease in to PULL over the gather, then a
                // hand-integrated SPRING_PRESS spring back to rest.
                if t <= GATHER_S {
                    let k = PULL_EASE.eval((t / GATHER_S) as f32);
                    self.pull_p = 1.0 + (PULL - 1.0) * k;
                    self.pull_v = 0.0;
                } else {
                    // Semi-implicit Euler, dt-clamped for determinism.
                    let step = (dt as f32).min(1.0 / 30.0);
                    let a = (-SPRING_K * (self.pull_p - 1.0) - SPRING_C * self.pull_v) / SPRING_M;
                    self.pull_v += a * step;
                    self.pull_p += self.pull_v * step;
                }
                any |= self.stage_scale.set(self.pull_p);

                // The screens crossfade across the middle of the travel (the
                // masked reveal is Tier 4; the band carries the wave read).
                let mix = smooth(0.25, 0.75, progress) as f32;
                any |= self.out_opacity.set(if target { 1.0 - mix } else { mix });
                any |= self.in_opacity.set(if target { mix } else { 1.0 - mix });

                // Geometry: the source in points, the reach past the far edge.
                let (w, h) = {
                    let shared = self.lock();
                    (shared.size[0], shared.size[1])
                };
                let vertical = matches!(self.wave_type, WaveType::Vertical);
                let source_px = [self.source[0] * w, self.source[1] * h];
                let travel_axis_max = if vertical { h } else { w };
                let sign: f32 = if self.source[if vertical { 1 } else { 0 }] >= 0.5 {
                    -1.0
                } else {
                    1.0
                };
                let reach = travel_axis_max + OVERSHOOT;
                let radius = (front as f32) * reach;
                let front_pos = source_px[if vertical { 1 } else { 0 }] + sign * radius;

                // The centre ring grows from the source instead of a band.
                if matches!(self.wave_type, WaveType::Center) {
                    let diag = (w * w + h * h).sqrt();
                    let disc_r = diag * 0.8;
                    let scale = (radius / disc_r).clamp(0.0, 4.0);
                    let _ = source_px;
                    any |= self.disc_scale.set(scale);
                    any |= self.disc_opacity.set(band_opacity);
                    any |= self.band_opacity.set(0.0);
                    any |= self.blur_opacity.set(0.0);
                    any |= self.core_opacity.set(0.0);
                } else {
                    // Band and blur and core ride the front on their strips.
                    let band_len = LEAD + TAIL;
                    let offset = if sign < 0.0 {
                        // Leading edge is the strip's start (top / left).
                        front_pos
                    } else {
                        front_pos - band_len
                    };
                    let off: [f32; 2] = if vertical {
                        [0.0, offset]
                    } else {
                        [offset, 0.0]
                    };
                    let blur_offset = if vertical {
                        [0.0, front_pos - 40.0]
                    } else {
                        [front_pos - 40.0, 0.0]
                    };
                    let core_offset = if vertical {
                        [0.0, front_pos - 20.0]
                    } else {
                        [front_pos - 20.0, 0.0]
                    };
                    any |= self.band_offset.set(off);
                    any |= self.blur_offset.set(blur_offset);
                    any |= self.core_offset.set(core_offset);
                    any |= self.band_opacity.set(band_opacity);
                    any |= self.blur_opacity.set(band_opacity * 0.9);
                    let core_gate = smooth(24.0, 110.0, f64::from(radius)) as f32;
                    any |= self.core_opacity.set(band_opacity * core_gate);
                    any |= self.disc_opacity.set(0.0);
                    any |= self.disc_scale.set(0.0);
                }

                // The rim drifts around the edges through the run and lingers.
                any |= self.rim_opacity.set(rim_opacity as f32);

                // The gather glow lives at the source; its position only
                // moves on the first tick of a run.
                let goff: [f32; 2] = [
                    source_px[0] - GATHER_SIZE / 2.0,
                    source_px[1] - GATHER_SIZE / 2.0,
                ];
                any |= self.gather_offset.set(goff);
                any |= self.gather_opacity.set(gather_opacity as f32);
                any |= self.gather_scale.set(gather_scale as f32);

                if t >= GATHER_S + duration + LINGER_S {
                    self.finish(target);
                }
            }
        }
        any
    }

    fn finish(&mut self, target: bool) {
        self.shown = target;
        self.phase = Phase::Idle;
        self.settled = Some(target);
    }
}

/// Renders a beUI wave reveal from the caller's [`WaveRevealState`]: the two
/// screens stacked and crossfaded, the whole stage riding the gather pull,
/// and the wave overlay (colour band, blur band, bright core, conic rim,
/// gather glow) driving its lanes from the state's clock. The caller sizes
/// the returned root — beUI's `className` slot.
///
/// ```rust,ignore
/// wave_reveal(&s.wave, first_screen_el, second_screen_el).w(420.0).h(320.0)
/// ```
pub fn wave_reveal(state: &WaveRevealState, children: El, revealed_content: El) -> El {
    let key = state.key.clone();
    let vertical = matches!(state.wave_type, WaveType::Vertical);
    let center = matches!(state.wave_type, WaveType::Center);

    // The palette stops (wrapped back to the first colour, beUI's `loop`).
    let mut stops: Vec<(f32, Color)> = Vec::new();
    let n = state.colors.len().max(1);
    for (i, c) in state.colors.iter().enumerate() {
        stops.push((i as f32 / n as f32, *c));
    }
    stops.push((1.0, state.colors[0]));
    let c0 = state.colors[0];
    let c2 = state.colors[2 % state.colors.len()];

    // Measure the stage so the clock's reach is the content's own.
    let shared = state.shared.clone();
    let measure = el()
        .key(format!("{key}.stage"))
        .w_full()
        .h_full()
        .on_layout_any(move |rect, tx: &mut Tx| {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if (shared.size[0] - rect[2]).abs() > 0.5 || (shared.size[1] - rect[3]).abs() > 0.5 {
                shared.size = [rect[2], rect[3]];
            }
            tx.live_only();
        })
        .child(
            el().key(format!("{key}.layer-out"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .live_opacity(&state.out_opacity)
                .child(children),
        )
        .child(
            el().key(format!("{key}.layer-in"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .live_opacity(&state.in_opacity)
                .child(revealed_content),
        );

    // The wave overlay's layers — siblings, each carrying its own static
    // mask and its own live lanes (nesting them would double-mask and
    // double-offset: the parent's mask and offset compose onto the child's).
    let band = if center {
        // The centre ring: a stage-sized disc with radial palette rings,
        // scaled from the source so the front stays curved.
        el().key(format!("{key}.disc"))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .origin(state.source[0], state.source[1])
            .live_scale(&state.disc_scale)
            .live_opacity(&state.disc_opacity)
            .radial_gradient(
                [state.source[0], state.source[1]],
                900.0,
                [
                    (0.0, c0),
                    (0.25, state.colors[1 % state.colors.len()]),
                    (0.5, state.colors[2 % state.colors.len()]),
                    (0.72, state.colors[3 % state.colors.len()]),
                    (0.9, state.colors[4 % state.colors.len()]),
                    (1.0, Color::srgba(0)),
                ],
            )
    } else {
        // The colour band: palette gradient along the strip, its own fade
        // mask doing beUI's bandMask (strongest at the front, long tail) —
        // the fade widths are normalized fractions of the strip's own box.
        let (lead_frac, tail_frac) = (LEAD / (LEAD + TAIL), TAIL / (LEAD + TAIL));
        // Up / left travel (the source sits past the middle): the leading
        // edge is the strip's start.
        let up = if vertical {
            state.source[1] >= 0.5
        } else {
            state.source[0] < 0.5
        };
        if vertical {
            el().key(format!("{key}.band"))
                .absolute(0.0, 0.0)
                .w_full()
                .h(LEAD + TAIL)
                .live_offset(&state.band_offset)
                .live_opacity(&state.band_opacity)
                .mask_fade_y(
                    if up { lead_frac } else { tail_frac },
                    if up { tail_frac } else { lead_frac },
                )
                .linear_gradient(std::f32::consts::FRAC_PI_2, stops.clone())
        } else {
            el().key(format!("{key}.band"))
                .absolute(0.0, 0.0)
                .w(LEAD + TAIL)
                .h_full()
                .live_offset(&state.band_offset)
                .live_opacity(&state.band_opacity)
                .mask_fade_x(
                    if up { lead_frac } else { tail_frac },
                    if up { tail_frac } else { lead_frac },
                )
                .linear_gradient(0.0, stops.clone())
        }
    };
    // The blur band: the same strip carrying beUI's backdrop blur under the
    // front (its own mask, strongest just behind the front).
    let blur = if center {
        el().key(format!("{key}.blur"))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
    } else if vertical {
        el().key(format!("{key}.blur"))
            .absolute(0.0, 0.0)
            .w_full()
            .h(LEAD + TAIL)
            .live_offset(&state.blur_offset)
            .live_opacity(&state.blur_opacity)
            .mask_fade_y(0.15, 0.72)
            .backdrop_blur(BLUR)
    } else {
        el().key(format!("{key}.blur"))
            .absolute(0.0, 0.0)
            .w(LEAD + TAIL)
            .h_full()
            .live_offset(&state.blur_offset)
            .live_opacity(&state.blur_opacity)
            .mask_fade_x(0.15, 0.72)
            .backdrop_blur(BLUR)
    };
    // The bright core right at the front: a thin white strip.
    let core = if center {
        el().key(format!("{key}.core"))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
    } else if vertical {
        el().key(format!("{key}.core"))
            .absolute(0.0, 0.0)
            .w_full()
            .h(50.0)
            .live_offset(&state.core_offset)
            .live_opacity(&state.core_opacity)
            .mask_fade_y(0.4, 0.6)
            .fill(Color::WHITE)
    } else {
        el().key(format!("{key}.core"))
            .absolute(0.0, 0.0)
            .w(50.0)
            .h_full()
            .live_offset(&state.core_offset)
            .live_opacity(&state.core_opacity)
            .mask_fade_x(0.4, 0.6)
            .fill(Color::WHITE)
    };

    // The rim: the glow the wave leaves on the edges — four strips (one per
    // edge), each a palette gradient running along the edge and fading out
    // toward the card's middle over beUI's 18 pt. beUI's rim is one conic
    // gradient sweeping around the frame (mask-composited to the frame and
    // drifting with time); Rune's masks are single-gradient and its gradient
    // stops are static, so the sweep becomes four static strips and the
    // angular drift is Tier 4.
    let rim_frame = |key: String, along: f32, horizontal: bool, start_edge: bool| {
        let strip = if horizontal {
            el().key(key)
                .absolute(0.0, if start_edge { 0.0 } else { RIM })
                .w_full()
                .h(RIM)
                .mask_fade_y(
                    if start_edge { 0.0 } else { 1.0 },
                    if start_edge { 1.0 } else { 0.0 },
                )
        } else {
            el().key(key)
                .absolute(if start_edge { 0.0 } else { RIM }, 0.0)
                .w(RIM)
                .h_full()
                .mask_fade_x(
                    if start_edge { 0.0 } else { 1.0 },
                    if start_edge { 1.0 } else { 0.0 },
                )
        };
        strip.linear_gradient(along, stops.clone())
    };
    let rim = el()
        .key(format!("{key}.rim"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .live_opacity(&state.rim_opacity)
        .a11y_hidden()
        .child(rim_frame(
            format!("{key}.rim.top"),
            std::f32::consts::FRAC_PI_2,
            true,
            true,
        ))
        .child(rim_frame(
            format!("{key}.rim.bottom"),
            std::f32::consts::FRAC_PI_2,
            true,
            false,
        ))
        .child(rim_frame(
            format!("{key}.rim.left"),
            std::f32::consts::PI,
            false,
            true,
        ))
        .child(rim_frame(
            format!("{key}.rim.right"),
            std::f32::consts::PI,
            false,
            false,
        ));

    // The gather glow: a blurred disc at the source, its alpha and scale
    // riding beUI's gather curves.
    let gather = el()
        .key(format!("{key}.gather"))
        .absolute(0.0, 0.0)
        .size(GATHER_SIZE, GATHER_SIZE)
        .live_offset(&state.gather_offset)
        .live_opacity(&state.gather_opacity)
        .live_scale(&state.gather_scale)
        .radius(GATHER_SIZE / 2.0)
        .blur(10.0)
        .radial_gradient(
            [0.5, 0.5],
            GATHER_SIZE / 2.0,
            [
                (0.0, Color::WHITE.alpha(0.9)),
                (0.22, c0),
                (0.42, c2),
                (0.7, Color::srgba(0)),
                (1.0, Color::srgba(0)),
            ],
        );

    el().key(key.clone())
        .clip_fade(0.0, 0.0, 0.0, 0.0)
        .origin(state.source[0], state.source[1])
        .live_scale(&state.stage_scale)
        .child(measure)
        .child(
            el().key(format!("{key}.overlay"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .a11y_hidden()
                .child(band)
                .child(blur)
                .child(core)
                .child(rim)
                .child(gather),
        )
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, Tx, col, text};

    use super::*;

    struct S {
        wave: WaveRevealState,
    }

    fn screen(label: &'static str) -> El {
        col()
            .w_full()
            .h_full()
            .center()
            .child(text(label).color(rune::Color::BLACK))
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        col()
            .size(460.0, 380.0)
            .items_start()
            .fill(crate::theme::theme(false).bg)
            .child(
                wave_reveal(&s.wave, screen("first"), screen("second"))
                    .w(420.0)
                    .h(320.0),
            )
    }

    fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
        s.wave.tick(now, tx);
        false
    }

    fn runtime(wave: WaveRevealState) -> Runtime<S> {
        let mut rt = Runtime::new(
            S { wave },
            view,
            (460.0, 380.0),
            Env {
                system_dark: false,
                scale: 2.0,
            },
        );
        rt.poll = Some(poll);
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

    fn drive(rt: &mut Runtime<S>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn the_reveal_mounts_both_screens_and_the_wave_overlay() {
        let rt = runtime(WaveRevealState::new().key("wave"));
        // Both screens stacked; the wave overlay's layers keyed beneath.
        let out = info(&rt, "wave.layer-out");
        let inside = info(&rt, "wave.layer-in");
        assert!(
            (out.opacity - 1.0).abs() < 0.01 && (inside.opacity - 0.0).abs() < 0.01,
            "idle shows the first screen: out {} in {}",
            out.opacity,
            inside.opacity
        );
        assert!(
            (out.rect[2] - 420.0).abs() < 1.0 && (out.rect[3] - 320.0).abs() < 1.0,
            "the layers fill the stage: {:?}",
            out.rect
        );
        for k in [
            "wave.overlay",
            "wave.band",
            "wave.blur",
            "wave.core",
            "wave.rim",
            "wave.gather",
        ] {
            info(&rt, k);
        }
        // Idle lanes: every overlay dark.
        assert!(info(&rt, "wave.band").opacity < 0.01, "the band rests dark");
        assert!(
            info(&rt, "wave.gather").opacity < 0.01,
            "the glow rests dark"
        );
    }

    #[test]
    fn flipping_runs_gather_travel_and_linger() {
        let mut rt = runtime(WaveRevealState::new().key("wave"));
        rt.state.wave.set(true);
        // Mid-gather: the glow is lit and the stage is pulled toward the
        // source (beUI's PULL 0.962 on its EASE_OUT).
        drive(&mut rt, 12);
        let root = info(&rt, "wave");
        assert!(
            root.scale < 0.995 && root.scale > 0.94,
            "the stage gathers toward the source: {}",
            root.scale
        );
        let glow = info(&rt, "wave.gather").opacity;
        assert!(glow > 0.1, "the gather glow is lit: {glow}");
        // Past the gather the glow fades; the band has left the bottom edge.
        drive(&mut rt, 40);
        assert!(
            info(&rt, "wave.gather").opacity < 0.02,
            "the glow fades once the wave leaves"
        );
        let band = info(&rt, "wave.band");
        assert!(
            band.opacity > 0.3,
            "the colour band is sweeping: {}",
            band.opacity
        );
        assert!(
            band.rect[1] < 320.0,
            "the band has moved off the bottom edge: {:?}",
            band.rect
        );
        // Half travel (t ≈ 1.22 s): the screens are mid-crossfade.
        drive(&mut rt, 22);
        let mid_in = info(&rt, "wave.layer-in").opacity;
        assert!(
            mid_in > 0.25 && mid_in < 0.75,
            "the screens crossfade behind the front: {mid_in}"
        );
        // After travel + linger the run settles on the revealed screen.
        drive(&mut rt, 140);
        assert!(!rt.state.wave.running(), "the run finishes");
        assert_eq!(
            rt.state.wave.take_settled(),
            Some(true),
            "one settled edge with the carried target"
        );
        assert!(rt.state.wave.take_settled().is_none(), "and only one");
        let out = info(&rt, "wave.layer-out").opacity;
        let inside = info(&rt, "wave.layer-in").opacity;
        assert!(
            (out - 0.0).abs() < 0.01 && (inside - 1.0).abs() < 0.01,
            "settled on the revealed screen: out {out} in {inside}"
        );
        assert!(
            info(&rt, "wave.band").opacity < 0.01,
            "the band rests dark again"
        );
    }

    #[test]
    fn reduced_motion_crossfades_without_the_wave() {
        let mut rt = runtime(WaveRevealState::new().key("wave").reduce_motion(true));
        rt.state.wave.set(true);
        drive(&mut rt, 3);
        // No band movement, no glow: the wave overlay stays dark.
        assert!(info(&rt, "wave.band").opacity < 0.01, "no colour band");
        assert!(info(&rt, "wave.gather").opacity < 0.01, "no gather glow");
        let band_y = info(&rt, "wave.band").rect[1];
        // The crossfade lands inside beUI's 0.2 s.
        drive(&mut rt, 15);
        assert!(!rt.state.wave.running(), "the crossfade finishes fast");
        assert_eq!(rt.state.wave.take_settled(), Some(true));
        assert!(
            (info(&rt, "wave.layer-in").opacity - 1.0).abs() < 0.01,
            "the revealed screen is up"
        );
        assert!(
            (info(&rt, "wave.band").rect[1] - band_y).abs() < 0.5,
            "the band never moved"
        );
    }

    #[test]
    fn flipping_back_runs_the_wave_toward_the_first_screen() {
        let mut rt = runtime(WaveRevealState::new().key("wave"));
        rt.state.wave.set(true);
        drive(&mut rt, 180);
        assert_eq!(rt.state.wave.take_settled(), Some(true));
        rt.state.wave.set(false);
        drive(&mut rt, 8);
        // The gather is anticipation only: the screens hold until the front
        // leaves, then the outgoing (revealed) screen dissolves.
        let held = info(&rt, "wave.layer-in").opacity;
        assert!(
            (held - 1.0).abs() < 0.01,
            "gather holds the screens: {held}"
        );
        drive(&mut rt, 52);
        let inside = info(&rt, "wave.layer-in").opacity;
        assert!(inside < 0.95, "the second screen dissolves: {inside}");
        drive(&mut rt, 180);
        assert_eq!(rt.state.wave.take_settled(), Some(false));
        assert!(
            (info(&rt, "wave.layer-out").opacity - 1.0).abs() < 0.01,
            "settled back on the first screen"
        );
    }

    #[test]
    fn the_centre_wave_grows_a_curved_disc() {
        let mut rt = runtime(
            WaveRevealState::new()
                .key("wave")
                .wave_type(WaveType::Center)
                .source([0.5, 0.5]),
        );
        rt.state.wave.set(true);
        drive(&mut rt, 60);
        // The disc's scale has grown past half the travel's reach, and the
        // band lanes stay dark (the disc carries the whole wave read).
        let disc_scale = info(&rt, "wave.disc").scale;
        assert!(disc_scale > 0.2, "the ring is growing: {disc_scale}");
        assert!(
            try_info(&rt, "wave.band").is_none(),
            "no strip bands on the centre wave"
        );
        assert!(info(&rt, "wave.disc").opacity > 0.5, "the disc is lit");
        drive(&mut rt, 130);
        assert_eq!(rt.state.wave.take_settled(), Some(true));
    }
}
