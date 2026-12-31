//! The beUI `Split-Flap` section (beui.dev's split-flap page), ported from
//! React + Motion to Rune element builders.
//!
//! beUI ships one component here: a departure board whose tiles turn their
//! flaps forward through the alphabet in 3D until each reaches its next
//! letter, one tile after another. This module ports the whole board —
//! [`split_flap`] renders it — with one structural change the two runtimes
//! force: beUI's tile runs its drum inside the component (the Web
//! Animations API plays each flap's `rotateX` fall and land, and `setTimeout`
//! chains the flaps), while Rune's builders are pure functions of state and
//! a freshly mounted element lands at its authored [`El::rotate_x`] at once
//! (a rotation only animates as a *change* on a persistent element, and the
//! presence lanes — `Transition`, `Sequence` beats — carry no rotation at
//! all). So the drum engine lives in a caller-owned [`SplitFlapBoard`]: the
//! board keeps each tile's phase machine, [`SplitFlapBoard::tick`] advances
//! them from the runtime clock and samples the pose — flap angles, faces and
//! shade opacities — and the poll returns true while anything moved, so the
//! runtime re-renders the board and the flap angles land as instant value
//! changes. The motion itself is untouched: the fall rides beUI's exact
//! `cubic-bezier(0.55, 0, 1, 0.45)` (its own ease token, documented as the
//! curve "for things that fall"), the land rides the hinge-specific
//! `cubic-bezier(0.3, 0.3, 0.8, 0.6)` swing, the last flap of a run turns
//! slower and kicks back 14° off the stop over beUI's `0.55 / 0.75` bounce
//! keyframes, flaps before the last turn at 0.7× pace like a drum already
//! spinning, every flap's speed jitters ±14 % around one (beUI's
//! `sin(seed · 12.9898 + step · 78.233) · 43758.5453` hash, ported
//! verbatim), and each tile waits out `delay + index × stagger` before its
//! first flap so a row cascades.
//!
//! The tile rebuilds beUI's four halves with Rune's own 3D lane. Each half
//! is a clipped box holding a full-glyph face positioned so the right half
//! shows (beUI's `h-1/2` over an `h-[200%]` span); the fall flap is the top
//! half turning about its bottom edge ([`El::origin`] `(0.5, 1.0)`, negative
//! [`El::rotate_x`] tips the top edge toward the viewer) and the land flap
//! is the bottom half turning about its top edge (`(0.5, 0.0)`, from +90° —
//! culled edge-on, Rune culls faces at or past ±90° like beUI's
//! `backface-visibility: hidden`) down to flat. Faces at or past ±90° are
//! culled, so a fallen fall flap simply disappears the way beUI's hidden
//! backface does, and beUI's `setFlaps(false)` visibility toggling is not
//! needed: a resting board's fall flap lies flat over the static top showing
//! the same glyph, and its land flap sits culled at +90°. beUI projects both
//! flaps from the tile's centre (`perspective: 4em`, `perspective-origin`
//! centre) while Rune ties the vanishing point to each flap's own origin —
//! the hinge — so the mid-turn foreshortening reads a touch different
//! around the edges; the 4em distance is ported as `4 × font size`. The
//! shade lanes ride the same clock: the falling flap darkens to 0.4, the
//! static top's shadow lifts from 0.3 to 0, the static bottom's falls from
//! 0 to 0.25, and the landing flap's 0.4 clears to 0 (the last flap's shade
//! following its bounce keyframes), all easing with their phases.
//!
//! The drum logic is beUI's verbatim: tiles are fixed slots laid out by
//! beUI's `layout` (upper-cased, sliced to `length`, padded per `align`), a
//! tile only flips *forward* through beUI's
//! `" ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:.,-/!?&' +"` drum, wrapping at the
//! end, and a farther target skips ahead so at most `max_flips` flaps
//! remain. A new target mid-run never cancels a flap in progress — the tile
//! finishes it and steers toward the new goal, the way beUI's loop re-reads
//! `goal` before every flap — and a change re-delays only the tiles that had
//! not started. [`SplitFlapBoard::set`] records the target without needing
//! the clock; the next [`SplitFlapBoard::tick`] stamps the run's start.
//! Under `reduce_motion` a change snaps the whole board to its goal the way
//! beUI's tiles honour `useReducedMotion`.
//!
//! Deferred from beUI's API with a note: `sound` plays a Web Audio tick as
//! flaps land (an audio lane — Rune's `rune-audio` crate is a separate
//! surface the headless port does not exercise), `onSettled` returns as
//! [`SplitFlapBoard::take_settled`], a once-per-run edge the caller's poll
//! can read, and beUI's `className` / `tileClassName` become the board's
//! font, colour and [`SplitFlapBoard::tile_fill`] knobs. beUI re-derives the
//! tile count from `length ?? value.length` on every render; the board fixes
//! it at construction, so a differently sized board is a new board.

use rune::{Align, Color, Direction, Easing, El, TextStyle, Tx, el, row, text};

use crate::theme::BeuiTheme;

/// The order of the flaps on every tile, like the drum of a real board.
pub const SPLIT_FLAP_CHARACTERS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:.,-/!?&' +";

/// Where the text sits when it is shorter than [`SplitFlapBoard::length`]
/// (beUI's `SplitFlapAlign`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlapAlign {
    /// Padded on the right (default).
    #[default]
    Left,
    /// Padded on the left.
    Right,
    /// Split between both ends, the extra space on the right.
    Center,
}

// Flaps before the last one turn at this share of `flip_duration`, like a
// drum that is already spinning.
const SPIN_PACE: f64 = 0.7;
// The last flap's landing, bounce included, takes this many falls.
const LAND_STRETCH: f64 = 1.9;
// How far the last flap kicks back up off the stop, in degrees.
const BOUNCE_DEG: f32 = 14.0;
// Each flap's speed varies by up to this share either way, so a row never
// turns in lockstep.
const JITTER: f64 = 0.14;

// The falling flap accelerates: beUI's ease token, documented as the curve
// for things that fall (a dropped ball, a toppled block).
const FALL_EASE: Easing = Easing::cubic(0.55, 0.0, 1.0, 0.45);
// The bottom half picks up the falling flap mid-swing, so it starts fast and
// keeps accelerating until it hits the stop. Specific to this hinge.
const SWING_EASE: Easing = Easing::cubic(0.3, 0.3, 0.8, 0.6);
// The bounce segment eases out toward the kick and falls back onto the stop.
const LAND_EASE: Easing = Easing::cubic(0.16, 1.0, 0.3, 1.0);

/// A steady pseudo-random factor around 1 for a tile and flap number (beUI's
/// jitter hash, ported verbatim).
fn jitter(seed: usize, step: usize) -> f64 {
    let noise = (seed as f64 * 12.9898 + step as f64 * 78.233).sin() * 43758.5453;
    1.0 + ((noise - noise.floor()) * 2.0 - 1.0) * JITTER
}

/// beUI's `layout`: upper-case the text, slice it to `length`, and pad with
/// blanks on the `align` side.
fn layout(text: &str, length: usize, align: FlapAlign) -> String {
    let upper: String = text.to_uppercase().chars().take(length).collect();
    let space = length.saturating_sub(upper.chars().count());
    let before = match align {
        FlapAlign::Right => space,
        FlapAlign::Center => space / 2,
        FlapAlign::Left => 0,
    };
    let mut out = " ".repeat(before);
    out.push_str(&upper);
    out.push_str(&" ".repeat(space - before));
    out
}

/// Next flap on the way from `from` to `to`, skipping ahead so at most
/// `max_flips` remain (beUI's `nextCharacter`).
fn next_character(from: char, to: char, characters: &str, max_flips: usize) -> char {
    let drum: Vec<char> = characters.chars().collect();
    let size = drum.len();
    let Some(target) = drum.iter().position(|c| *c == to) else {
        return to;
    };
    let current = drum.iter().position(|c| *c == from);
    let distance = match current {
        None => size,
        Some(c) => (target + size - c) % size,
    };
    if distance > max_flips {
        return drum[(target + size + 1 - max_flips.min(size)) % size];
    }
    // beUI reads `current + 1` even when `from` is off the drum (its index is
    // −1 there, which wraps to the drum's first character).
    let current = current.map_or(-1_i64, |c| c as i64);
    drum[((current + 1).rem_euclid(size as i64)) as usize]
}

/// One flap's rendered pose: the angle it sits at, the glyph it shows and
/// how dark its shade lane is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FlapPose {
    /// Radians about the flap's hinge; the fall runs 0 → −π/2, the land
    /// +π/2 → 0 (the last flap kicking to +14° on the way).
    angle: f32,
    face: char,
    shade: f32,
}

/// One tile's rendered pose — what [`split_flap`] draws for it this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TilePose {
    top: char,
    bottom: char,
    /// The falling flap's shadow lifting off the static top.
    top_shade: f32,
    /// The falling flap's shadow settling onto the static bottom.
    bottom_shade: f32,
    fall: FlapPose,
    land: FlapPose,
}

impl TilePose {
    /// A resting tile: both statics show the letter, the fall flap lies flat
    /// over the top half with the same glyph (so nothing reads beneath it)
    /// and the land flap sits culled at +90°.
    fn rest(shown: char) -> TilePose {
        TilePose {
            top: shown,
            bottom: shown,
            top_shade: 0.0,
            bottom_shade: 0.0,
            fall: FlapPose {
                angle: 0.0,
                face: shown,
                shade: 0.0,
            },
            land: FlapPose {
                angle: std::f32::consts::FRAC_PI_2,
                face: shown,
                shade: 0.0,
            },
        }
    }
}

/// One flap in a tile's drum run: the letters it swaps, whether it is the
/// run's last, its jittered pace and the clock time it ends.
#[derive(Clone, Copy, Debug)]
struct Flap {
    from: char,
    to: char,
    last: bool,
    step: usize,
    dur: f64,
    end: f64,
}

/// Where a tile's drum stands. `Wait` holds the tile's start delay; `Fall`
/// and `Land` carry the flap in progress.
#[derive(Clone, Copy, Debug)]
enum Phase {
    Idle,
    Wait { end: f64 },
    Fall(Flap),
    Land(Flap),
}

/// One tile's clock: the letter it shows, the one it is heading for and the
/// phase machine between them.
#[derive(Clone, Copy, Debug)]
struct TileClock {
    index: usize,
    shown: char,
    goal: char,
    step: usize,
    phase: Phase,
}

/// The board's own font: beUI's departure board ships `font-mono
/// font-semibold leading-none`, so the default fixes the line height at the
/// point size the way `leading-none` does.
const DEFAULT_FONT: TextStyle = TextStyle::new(13.0, 600.0).mono().lh(13.0);

/// The caller-owned split-flap board: beUI's component state plus the drum
/// clock. Hold it in your state, [`SplitFlapBoard::set`] a new text from a
/// handler, call [`SplitFlapBoard::tick`] from the poll every frame, and
/// hand the board to [`split_flap`] in the view.
///
/// ```
/// # use beui::{SplitFlapBoard, split_flap, theme};
/// # use rune::{Cx, El, Tx};
/// struct S {
///     board: SplitFlapBoard,
/// }
///
/// fn view(s: &S, _: &mut Cx<S>) -> El {
///     split_flap(&s.board, &theme(false))
/// }
///
/// fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
///     s.board.tick(now, tx)
/// }
/// ```
#[derive(Clone, Debug)]
pub struct SplitFlapBoard {
    key: String,
    value: String,
    length: Option<usize>,
    align: FlapAlign,
    characters: String,
    max_flips: usize,
    flip_duration: f32,
    stagger: f32,
    delay: f32,
    reduce_motion: bool,
    font: Option<TextStyle>,
    color: Option<Color>,
    tile_fill: Option<Color>,

    /// Knobs changed after construction re-derive the tiles (a differently
    /// sized board is a new board).
    layout_dirty: bool,
    tiles: Vec<TileClock>,
    pose: Vec<TilePose>,
    /// A target recorded by [`SplitFlapBoard::set`], waiting for the next
    /// tick to stamp the run's start against the runtime clock.
    pending: Option<String>,
    /// Set once per run, after the last tile lands.
    settled_edge: bool,
    run_active: bool,
}

impl SplitFlapBoard {
    /// A board of beUI's defaults showing `value` — one tile per character,
    /// left-aligned, flipping forward through [`SPLIT_FLAP_CHARACTERS`] at
    /// most 10 flaps per change, 0.08 s falls and 0.03 s neighbour stagger.
    /// Nothing flips on mount (beUI's `initialValue` default).
    pub fn new(value: impl Into<String>) -> SplitFlapBoard {
        let value = value.into();
        let mut board = SplitFlapBoard {
            key: "flap".into(),
            value: value.clone(),
            length: None,
            align: FlapAlign::Left,
            characters: SPLIT_FLAP_CHARACTERS.into(),
            max_flips: 10,
            flip_duration: 0.08,
            stagger: 0.03,
            delay: 0.0,
            reduce_motion: false,
            font: None,
            color: None,
            tile_fill: None,
            layout_dirty: false,
            tiles: Vec::new(),
            pose: Vec::new(),
            pending: None,
            settled_edge: false,
            run_active: false,
        };
        board.relayout();
        board
    }

    /// The board's element key; every tile and half keys beneath it.
    pub fn key(mut self, key: impl Into<String>) -> SplitFlapBoard {
        self.key = key.into();
        self
    }

    /// Number of tiles. Shorter text is padded with blanks and longer text
    /// is cut. Default: the length of the value the board was built with.
    pub fn length(mut self, n: usize) -> SplitFlapBoard {
        self.length = Some(n);
        self.layout_dirty = true;
        self
    }

    /// Where the text sits when it is shorter than the tile count.
    pub fn align(mut self, align: FlapAlign) -> SplitFlapBoard {
        self.align = align;
        self.layout_dirty = true;
        self
    }

    /// Flap order on every tile. A tile only flips forward through it,
    /// wrapping at the end. Default: [`SPLIT_FLAP_CHARACTERS`].
    pub fn characters(mut self, drum: impl Into<String>) -> SplitFlapBoard {
        self.characters = drum.into();
        self.layout_dirty = true;
        self
    }

    /// Most flaps a tile turns per change; the rest of the drum is skipped.
    /// Default: 10.
    pub fn max_flips(mut self, n: usize) -> SplitFlapBoard {
        self.max_flips = n.max(1);
        self
    }

    /// Seconds for one flap to fall. Default: 0.08.
    pub fn flip_duration(mut self, secs: f32) -> SplitFlapBoard {
        self.flip_duration = if secs.is_finite() && secs > 0.0 {
            secs
        } else {
            0.08
        };
        self
    }

    /// Seconds between neighbouring tiles starting. Default: 0.03.
    pub fn stagger(mut self, secs: f32) -> SplitFlapBoard {
        self.stagger = if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            0.03
        };
        self
    }

    /// Seconds before the first tile starts, to cascade several rows.
    /// Default: 0.
    pub fn delay(mut self, secs: f32) -> SplitFlapBoard {
        self.delay = if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            0.0
        };
        self
    }

    /// Snap changes straight to the goal, the way beUI's tiles honour
    /// `useReducedMotion`. Wire the system flag from your shell.
    pub fn reduce_motion(mut self, yes: bool) -> SplitFlapBoard {
        self.reduce_motion = yes;
        self
    }

    /// Toggles reduced motion in place, the way a shell syncs the system
    /// `Cx::reduced_motion` flag without replacing the board's clocks.
    pub fn set_reduce_motion(&mut self, yes: bool) {
        self.reduce_motion = yes;
    }

    /// The board's font (beUI's `font-mono font-semibold leading-none`).
    pub fn font(mut self, font: TextStyle) -> SplitFlapBoard {
        self.font = Some(font);
        self
    }

    /// The glyph colour (beUI's `text-foreground`).
    pub fn color(mut self, color: Color) -> SplitFlapBoard {
        self.color = Some(color);
        self
    }

    /// The tile surface (beUI's `bg-muted`, styled per tile via
    /// `tileClassName`).
    pub fn tile_fill(mut self, color: Color) -> SplitFlapBoard {
        self.tile_fill = Some(color);
        self
    }

    /// The text the board is showing — the last value handed to
    /// [`SplitFlapBoard::set`] (or the one it was built with), unpadded, the
    /// way beUI's screen-reader span reads it.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Whether every tile has settled on the current text.
    pub fn settled(&self) -> bool {
        self.tiles
            .iter()
            .all(|t| matches!(t.phase, Phase::Idle) && t.shown == t.goal)
    }

    /// Takes beUI's `onSettled`: true once per change, after the last tile
    /// has landed on the new text.
    pub fn take_settled(&mut self) -> bool {
        std::mem::take(&mut self.settled_edge)
    }

    /// The resolved tile count.
    fn length_val(&self) -> usize {
        self.length.unwrap_or_else(|| self.value.chars().count())
    }

    /// Re-derives the tiles from the knobs (beUI's `layout`): a resting
    /// board showing the current value, one tile per character.
    fn relayout(&mut self) {
        self.layout_dirty = false;
        let laid = layout(&self.value, self.length_val(), self.align);
        self.tiles = laid
            .chars()
            .enumerate()
            .map(|(i, c)| TileClock {
                index: i,
                shown: c,
                goal: c,
                step: 0,
                phase: Phase::Idle,
            })
            .collect();
        self.pose = laid.chars().map(TilePose::rest).collect();
        self.run_active = false;
    }

    /// Records a new text for the board. Runs in a handler, so it does not
    /// need the clock: the next [`SplitFlapBoard::tick`] stamps the run's
    /// start. Tiles that had not started yet wait out their `delay + index ×
    /// stagger` again; one already mid-run just steers toward the new goal,
    /// finishing the flap it is on (beUI's loop re-reads `goal` before every
    /// flap).
    pub fn set(&mut self, value: impl Into<String>) {
        self.pending = Some(value.into());
    }

    /// Advances the drum to the runtime clock and publishes the pose.
    /// Returns whether anything moved — return it from your poll so the
    /// runtime re-renders the board while it runs. The publish is an instant
    /// transaction: the flap angles are the clock's own samples, so no
    /// spring may chase them.
    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.layout_dirty {
            self.relayout();
        }
        let mut moved = false;
        if let Some(value) = self.pending.take() {
            self.value = value;
            let laid = layout(&self.value, self.length_val(), self.align);
            let chars: Vec<char> = laid.chars().collect();
            for (i, tile) in self.tiles.iter_mut().enumerate() {
                tile.goal = chars.get(i).copied().unwrap_or(' ');
                if matches!(tile.phase, Phase::Idle) && tile.shown != tile.goal {
                    tile.step = 0;
                    tile.phase = Phase::Wait {
                        end: now + self.delay as f64 + i as f64 * self.stagger as f64,
                    };
                }
            }
            self.run_active = self
                .tiles
                .iter()
                .any(|t| t.shown != t.goal || !matches!(t.phase, Phase::Idle));
            moved = true;
        }
        for i in 0..self.tiles.len() {
            moved |= if self.reduce_motion {
                self.snap_tile(i)
            } else {
                self.advance_tile(i, now)
            };
        }
        if self.run_active && self.tiles.iter().all(|t| matches!(t.phase, Phase::Idle)) {
            self.run_active = false;
            self.settled_edge = true;
        }
        let fresh = self.sample(now);
        if fresh != self.pose {
            self.pose = fresh;
            tx.instant();
            moved = true;
        }
        moved
    }

    /// The reduced-motion path: a change lands the whole tile at its goal,
    /// the way beUI's tiles set both statics and stop.
    fn snap_tile(&mut self, i: usize) -> bool {
        let tile = &mut self.tiles[i];
        if matches!(tile.phase, Phase::Idle) && tile.shown == tile.goal {
            return false;
        }
        tile.shown = tile.goal;
        tile.phase = Phase::Idle;
        true
    }

    /// One tile's phase machine: wait out the start delay, fall, land, and
    /// either rest or begin the next flap. A new target never cancels a flap
    /// in progress; the next flap reads the goal afresh.
    fn advance_tile(&mut self, i: usize, now: f64) -> bool {
        let drum = self.characters.clone();
        let max_flips = self.max_flips;
        let flip = self.flip_duration as f64;
        let tile = &mut self.tiles[i];
        match tile.phase {
            Phase::Wait { end } if now >= end => {
                let (from, to) = (tile.shown, tile.goal);
                let next = next_character(from, to, &drum, max_flips);
                tile.phase = begin_flap(from, next, next == to, tile.index, tile.step, flip, end);
                true
            }
            Phase::Fall(flap) if now >= flap.end => {
                let pace = flip * jitter(tile.index, flap.step);
                let stretch = if flap.last { LAND_STRETCH } else { SPIN_PACE };
                tile.phase = Phase::Land(Flap {
                    dur: pace * stretch,
                    end: flap.end + pace * stretch,
                    ..flap
                });
                true
            }
            Phase::Land(flap) if now >= flap.end => {
                tile.shown = flap.to;
                tile.step += 1;
                if tile.shown == tile.goal {
                    tile.phase = Phase::Idle;
                } else {
                    let (from, to) = (tile.shown, tile.goal);
                    let next = next_character(from, to, &drum, max_flips);
                    tile.phase = begin_flap(
                        from,
                        next,
                        next == to,
                        tile.index,
                        tile.step,
                        flip,
                        flap.end,
                    );
                }
                true
            }
            _ => false,
        }
    }

    /// Samples what every tile should draw at `now`.
    fn sample(&self, now: f64) -> Vec<TilePose> {
        self.tiles
            .iter()
            .map(|tile| match tile.phase {
                Phase::Idle | Phase::Wait { .. } => TilePose::rest(tile.shown),
                Phase::Fall(flap) => {
                    let e = FALL_EASE.eval(progress(now, &flap)) as f64;
                    TilePose {
                        top: flap.to,
                        bottom: flap.from,
                        top_shade: (0.3 * (1.0 - e)) as f32,
                        bottom_shade: (0.25 * e) as f32,
                        fall: FlapPose {
                            angle: -std::f32::consts::FRAC_PI_2 * e as f32,
                            face: flap.from,
                            shade: (0.4 * e) as f32,
                        },
                        land: FlapPose {
                            angle: std::f32::consts::FRAC_PI_2,
                            face: flap.to,
                            shade: 0.0,
                        },
                    }
                }
                Phase::Land(flap) => {
                    let p = progress(now, &flap);
                    TilePose {
                        top: flap.to,
                        bottom: flap.from,
                        top_shade: 0.0,
                        bottom_shade: 0.25,
                        fall: FlapPose {
                            angle: -std::f32::consts::FRAC_PI_2,
                            face: flap.from,
                            shade: 0.4,
                        },
                        land: FlapPose {
                            angle: land_angle(&flap, p),
                            face: flap.to,
                            shade: land_shade(&flap, p),
                        },
                    }
                }
            })
            .collect()
    }
}

/// A flap's fall: beUI's pace jittered per tile and step, the last flap
/// turning at full pace and the ones before it spinning at 0.7×.
fn begin_flap(
    from: char,
    to: char,
    last: bool,
    seed: usize,
    step: usize,
    flip: f64,
    start: f64,
) -> Phase {
    let pace = flip * jitter(seed, step);
    Phase::Fall(Flap {
        from,
        to,
        last,
        step,
        dur: pace * if last { 1.0 } else { SPIN_PACE },
        end: start + pace * if last { 1.0 } else { SPIN_PACE },
    })
}

/// Clamped progress through a flap's current segment.
fn progress(now: f64, flap: &Flap) -> f32 {
    if flap.dur <= 0.0 {
        return 1.0;
    }
    (((now - (flap.end - flap.dur)) / flap.dur).clamp(0.0, 1.0)) as f32
}

/// The landing flap's angle through its swing: a plain hinge swing for the
/// flaps before the last, beUI's three-segment bounce for the last one —
/// down to the stop by 0.55, kicked back 14° by 0.75, settled by 1.0.
fn land_angle(flap: &Flap, p: f32) -> f32 {
    if !flap.last {
        return std::f32::consts::FRAC_PI_2 * (1.0 - SWING_EASE.eval(p));
    }
    if p < 0.55 {
        // +90° → 0° on the swing curve.
        std::f32::consts::FRAC_PI_2 * (1.0 - SWING_EASE.eval(p / 0.55))
    } else if p < 0.75 {
        // 0° → +14°: kicking back off the stop, easing out.
        BOUNCE_DEG.to_radians() * LAND_EASE.eval((p - 0.55) / 0.2)
    } else {
        // +14° → 0°: falling back onto the stop.
        BOUNCE_DEG.to_radians() * (1.0 - FALL_EASE.eval((p - 0.75) / 0.25))
    }
}

/// The landing flap's shade: 0.4 clearing to 0 over the swing, the last
/// flap's dipping back to 0.08 as it kicks (beUI's bounce keyframes, the
/// two later segments linear the way Web Animations defaults them).
fn land_shade(flap: &Flap, p: f32) -> f32 {
    if !flap.last {
        return 0.4 * (1.0 - SWING_EASE.eval(p));
    }
    if p < 0.55 {
        0.4 * (1.0 - SWING_EASE.eval(p / 0.55))
    } else if p < 0.75 {
        0.08 * ((p - 0.55) / 0.2)
    } else {
        0.08 * (1.0 - (p - 0.75) / 0.25)
    }
}

/// The tile's fixed geometry, resolved from the board font once per build
/// (beUI's `h-[1.4em] w-[1em]`, `rounded-[0.14em]`, `gap-[0.1em]`,
/// `perspective:4em`, the `0.04em` midline).
struct Metrics {
    size: f32,
    tile_w: f32,
    tile_h: f32,
    half: f32,
    line: f32,
    /// Where the face's line box sits so the glyph centres on the tile.
    face_y: f32,
    radius: f32,
    mid_h: f32,
    persp: f32,
}

impl Metrics {
    fn of(font: TextStyle) -> Metrics {
        let size = font.size;
        let line = font.line_px();
        let tile_h = 1.4 * size;
        Metrics {
            size,
            tile_w: size,
            tile_h,
            half: 0.7 * size,
            line,
            face_y: (tile_h - line) * 0.5,
            radius: 0.14 * size,
            mid_h: 0.04 * size,
            persp: 4.0 * size,
        }
    }
}

/// Renders a beUI split-flap board from the caller's [`SplitFlapBoard`].
/// The board's clock ([`SplitFlapBoard::tick`], from the poll) owns every
/// angle and face; this only draws the pose it is showing.
///
/// ```rust,ignore
/// split_flap(&s.board, &t)
/// ```
pub fn split_flap(board: &SplitFlapBoard, t: &BeuiTheme) -> El {
    let font = board.font.unwrap_or(DEFAULT_FONT);
    let color = board.color.unwrap_or(t.text);
    let fill = board.tile_fill.unwrap_or(t.control_track);
    let m = Metrics::of(font);
    let mut root = row()
        .key(board.key.clone())
        .dir(Direction::Ltr)
        .role("text")
        .label(board.value.clone())
        .gap(0.1 * m.size)
        .a11y_hidden();
    for (i, pose) in board.pose.iter().enumerate() {
        root = root.child(flap_tile(&board.key, i, pose, font, color, fill, t.bg, &m));
    }
    root
}

/// One tile: the four halves and the midline, beUI's
/// `data-slot="split-flap-tile"`.
#[allow(clippy::too_many_arguments)]
fn flap_tile(
    root_key: &str,
    i: usize,
    pose: &TilePose,
    font: TextStyle,
    color: Color,
    fill: Color,
    bg: Color,
    m: &Metrics,
) -> El {
    let k = format!("{root_key}.{i}");
    // The static top half: the letter the flap falls away to reveal, its
    // shadow lifting as the fall progresses.
    let top = el()
        .key(format!("{k}.st"))
        .absolute(0.0, 0.0)
        .w_full()
        .h(m.half)
        .clip_soft(0.0)
        .a11y_hidden()
        .child(face(format!("{k}.st.t"), pose.top, font, color, 0.0, m))
        .child(shade(format!("{k}.st.sh"), pose.top_shade));
    // The static bottom half: the letter that is still showing until the
    // landing flap covers it.
    let bottom = el()
        .key(format!("{k}.sb"))
        .absolute(0.0, m.half)
        .w_full()
        .h(m.half)
        .clip_soft(0.0)
        .a11y_hidden()
        .child(face(
            format!("{k}.sb.t"),
            pose.bottom,
            font,
            color,
            -m.half,
            m,
        ))
        .child(shade(format!("{k}.sb.sh"), pose.bottom_shade));
    // The falling flap: the top half turning forward about its bottom edge —
    // the hinge — with its shade darkening as it falls.
    let fall = el()
        .key(format!("{k}.f"))
        .absolute(0.0, 0.0)
        .w_full()
        .h(m.half)
        .origin(0.5, 1.0)
        .rotate_x(pose.fall.angle)
        .perspective(m.persp)
        .clip_soft(0.0)
        .a11y_hidden()
        .child(face(
            format!("{k}.f.t"),
            pose.fall.face,
            font,
            color,
            0.0,
            m,
        ))
        .child(shade(format!("{k}.f.sh"), pose.fall.shade));
    // The landing flap: the bottom half swinging down from culled +90° to
    // flat about its top edge — the same hinge.
    let land = el()
        .key(format!("{k}.l"))
        .absolute(0.0, m.half)
        .w_full()
        .h(m.half)
        .origin(0.5, 0.0)
        .rotate_x(pose.land.angle)
        .perspective(m.persp)
        .clip_soft(0.0)
        .a11y_hidden()
        .child(face(
            format!("{k}.l.t"),
            pose.land.face,
            font,
            color,
            -m.half,
            m,
        ))
        .child(shade(format!("{k}.l.sh"), pose.land.shade));
    // The gap between the two halves of the drum.
    let midline = el()
        .key(format!("{k}.mid"))
        .absolute(0.0, m.half - m.mid_h * 0.5)
        .w_full()
        .h(m.mid_h)
        .fill(bg.alpha(0.7))
        .a11y_hidden();
    el().key(k)
        .w(m.tile_w)
        .h(m.tile_h)
        .fill(fill)
        .radius(m.radius)
        .a11y_hidden()
        .child(top)
        .child(bottom)
        .child(fall)
        .child(land)
        .child(midline)
}

/// One half's glyph: a line-height box positioned so the glyph centres on
/// the tile (beUI's `h-[200%]` span centred in the half).
fn face(key: String, c: char, font: TextStyle, color: Color, dy: f32, m: &Metrics) -> El {
    text(c.to_string())
        .key(key)
        .font(font)
        .color(color)
        .absolute(0.0, m.face_y + dy)
        .w_full()
        .h(m.line)
        .align(Align::Center)
}

/// One shade lane: a black overlay whose opacity the clock drives.
fn shade(key: String, opacity: f32) -> El {
    el().key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .opacity(opacity)
        .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, Tx, col};

    use super::*;

    struct S {
        board: SplitFlapBoard,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        col()
            .size(420.0, 120.0)
            .center()
            .fill(crate::theme::theme(false).bg)
            .child(split_flap(&s.board, &crate::theme::theme(false)))
    }

    fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
        s.board.tick(now, tx)
    }

    fn runtime(board: SplitFlapBoard) -> Runtime<S> {
        let mut rt = Runtime::new(
            S { board },
            view,
            (420.0, 120.0),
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

    fn drive(rt: &mut Runtime<S>, secs: f64) {
        for _ in 0..(secs * 60.0).ceil() as usize {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn board_lays_out_fixed_tiles_and_reads_the_text() {
        let rt = runtime(SplitFlapBoard::new("AB").key("b"));
        let root = info(&rt, "b");
        assert_eq!(root.role, "text", "the board announces itself as text");
        assert_eq!(root.label.as_deref(), Some("AB"), "and reads its text");
        let t0 = info(&rt, "b.0");
        let t1 = info(&rt, "b.1");
        // beUI's tile is 1em wide and 1.4em tall, with a 0.1em gap.
        assert!(
            (t0.rect[2] - DEFAULT_FONT.size).abs() < 0.5,
            "tile width is 1em: {}",
            t0.rect[2]
        );
        assert!(
            (t0.rect[3] - 1.4 * DEFAULT_FONT.size).abs() < 0.5,
            "tile height is 1.4em: {}",
            t0.rect[3]
        );
        assert!(
            (t1.rect[0] - t0.rect[0] - DEFAULT_FONT.size * 1.1).abs() < 0.5,
            "tiles sit a 0.1em gap apart: {} vs {}",
            t1.rect[0],
            t0.rect[0]
        );
        // A resting tile shows the letter on every face: both statics, the
        // fall flap lying flat over the top and the land flap culled below.
        for k in ["b.0.st.t", "b.0.sb.t", "b.0.f.t", "b.0.l.t"] {
            assert_eq!(
                info(&rt, k).text.as_deref(),
                Some("A"),
                "{k} shows the letter at rest"
            );
        }
        assert_eq!(info(&rt, "b.1.st.t").text.as_deref(), Some("B"));
        // The midline rides the seam between the halves.
        let mid = info(&rt, "b.0.mid");
        let seam = t0.rect[1] + 0.7 * DEFAULT_FONT.size;
        assert!(
            (mid.rect[1] + mid.rect[3] * 0.5 - seam).abs() < 0.4,
            "the midline centres on the seam: {} vs {seam}",
            mid.rect[1]
        );
    }

    #[test]
    fn tiles_step_their_flaps_one_after_another() {
        // A → D is three flaps on tile 1, A → C two on tile 2, and tile 0
        // (A → A) never turns. The wide stagger holds tile 2 back a third of
        // a second, so mid-flap one tile turns while its neighbour waits.
        let mut rt = runtime(
            SplitFlapBoard::new("AAA")
                .key("b")
                .flip_duration(1.0)
                .stagger(0.3),
        );
        let rest_fall = info(&rt, "b.1.f").rect;
        rt.update(|s, _| s.board.set("ADC"));
        drive(&mut rt, 0.5);
        // Tile 1 is mid-fall toward B: the falling flap shows the old letter,
        // the static top beneath it already shows the one being revealed.
        assert_eq!(fall_rect_face(&rt, "b.1"), "A");
        assert_eq!(info(&rt, "b.1.st.t").text.as_deref(), Some("B"));
        assert_eq!(info(&rt, "b.1.l.t").text.as_deref(), Some("B"));
        // Tile 2 still waits out its stagger at its old letter.
        assert_eq!(info(&rt, "b.2.st.t").text.as_deref(), Some("A"));
        assert_eq!(fall_rect_face(&rt, "b.2"), "A");
        // Tile 0 has nowhere to drum to and never moves.
        assert_eq!(info(&rt, "b.0.st.t").text.as_deref(), Some("A"));
        assert_eq!(fall_rect_face(&rt, "b.0"), "A");
        // Deep into the fall the flap is turned well out of its flat box
        // (the projected quad foreshortens and bulges under the 4em
        // perspective), and tile 2 has started its own by now.
        drive(&mut rt, 0.55);
        let fall = info(&rt, "b.1.f");
        assert!(
            (fall.rect[2] - rest_fall[2]).abs() > 0.5 || (fall.rect[1] - rest_fall[1]).abs() > 0.5,
            "the falling flap is turned out of its flat box: {:?} vs {rest_fall:?}",
            fall.rect
        );
        assert_eq!(
            fall_rect_face(&rt, "b.2"),
            "A",
            "tile 2 is on its own first flap"
        );
        // The row settles on the new text and reports it once.
        drive(&mut rt, 8.0);
        assert!(rt.state.board.settled(), "the board settles");
        assert_eq!(info(&rt, "b.1.st.t").text.as_deref(), Some("D"));
        assert_eq!(info(&rt, "b.1.sb.t").text.as_deref(), Some("D"));
        assert_eq!(info(&rt, "b.2.st.t").text.as_deref(), Some("C"));
        assert!(rt.state.board.take_settled(), "one settled edge per run");
        assert!(!rt.state.board.take_settled(), "and only one");
    }

    fn fall_rect_face(rt: &Runtime<S>, tile: &str) -> String {
        info(rt, &format!("{tile}.f.t")).text.unwrap_or_default()
    }

    #[test]
    fn a_far_target_skips_ahead_so_max_flips_remain() {
        let mut rt = runtime(SplitFlapBoard::new("A").key("b").flip_duration(1.0));
        rt.update(|s, _| s.board.set("Z"));
        drive(&mut rt, 0.5);
        // A → Z is 25 drum steps; at most 10 flaps remain, so the first flap
        // skips straight to the character ten flaps before Z (beUI's
        // `target − maxFlips + 1` hop).
        let drum: Vec<char> = SPLIT_FLAP_CHARACTERS.chars().collect();
        let target = drum.iter().position(|c| *c == 'Z').unwrap();
        let skip = drum[(target + drum.len() + 1 - 10) % drum.len()];
        assert_eq!(
            info(&rt, "b.0.st.t").text.as_deref(),
            Some(skip.to_string().as_str())
        );
        assert_eq!(fall_rect_face(&rt, "b.0"), "A");
        drive(&mut rt, 12.0);
        assert_eq!(info(&rt, "b.0.st.t").text.as_deref(), Some("Z"));
    }

    #[test]
    fn the_last_flap_turns_slower_kicks_back_and_the_run_settles() {
        let mut rt = runtime(SplitFlapBoard::new("AA").key("b").flip_duration(1.0));
        rt.update(|s, _| s.board.set("AC"));
        // Tile 1's run: A→B spins at 0.7× pace, then B→C is the last flap —
        // full pace on the fall and a 1.9× landing with the 14° kick. The
        // boundaries are computable because the clock and the test share the
        // same jitter hash, and the pending target stamps on the first tick.
        let pace0 = 1.0 * jitter(1, 0);
        let pace1 = 1.0 * jitter(1, 1);
        let start = 1.0 / 60.0;
        let land1_start = start + pace0 * SPIN_PACE + pace0 * SPIN_PACE + pace1;
        let land1 = pace1 * LAND_STRETCH;
        // The landing itself: still high mid-swing, visibly turned by the
        // time it is halfway down.
        drive(&mut rt, land1_start + land1 * 0.3);
        let high = info(&rt, "b.1.l").rect;
        drive(&mut rt, land1 * 0.2);
        let low = info(&rt, "b.1.l").rect;
        assert!(
            (high[3] - low[3]).abs() > 0.5 || (high[1] - low[1]).abs() > 0.5,
            "the landing flap swings down through its land: {high:?} then {low:?}"
        );
        // The kick: beUI's bounce keyframes dip the shade to 0 at 0.55 and
        // back up to 0.08 by 0.75 — a plain swing land never does that.
        drive(&mut rt, land1 * 0.08);
        assert!(
            info(&rt, "b.1.l.sh").opacity < 0.02,
            "the shade clears at the stop"
        );
        drive(&mut rt, land1 * 0.14);
        assert!(
            info(&rt, "b.1.l.sh").opacity > 0.05,
            "the shade dips back up under the kick"
        );
        // A spin landing would be over by now; the stretched landing is
        // still holding the old letter on the static bottom.
        drive(&mut rt, land1 * 0.13);
        assert_eq!(
            info(&rt, "b.1.sb.t").text.as_deref(),
            Some("B"),
            "the 1.9× landing is still running where a spin land would be done"
        );
        drive(&mut rt, land1 * 0.22 + 0.4);
        assert!(rt.state.board.settled(), "the run settles after the bounce");
        assert_eq!(info(&rt, "b.1.st.t").text.as_deref(), Some("C"));
        assert_eq!(info(&rt, "b.1.sb.t").text.as_deref(), Some("C"));
        assert!(rt.state.board.take_settled());
    }

    #[test]
    fn short_text_pads_per_align() {
        let mut rt = runtime(
            SplitFlapBoard::new("AB")
                .key("b")
                .length(6)
                .align(FlapAlign::Right),
        );
        assert_eq!(info(&rt, "b.4.st.t").text.as_deref(), Some("A"));
        assert_eq!(info(&rt, "b.5.st.t").text.as_deref(), Some("B"));
        assert_eq!(info(&rt, "b.0.st.t").text.as_deref(), Some(" "));
        assert!(
            try_info(&rt, "b.6").is_none(),
            "the tile count is fixed at six"
        );
        rt.update(|s, _| s.board.set("HI"));
        drive(&mut rt, 6.0);
        assert_eq!(info(&rt, "b.4.st.t").text.as_deref(), Some("H"));
        assert_eq!(info(&rt, "b.5.st.t").text.as_deref(), Some("I"));
    }

    #[test]
    fn reduce_motion_snaps_the_board_to_the_goal() {
        let mut rt = runtime(
            SplitFlapBoard::new("GATE 07")
                .key("b")
                .length(8)
                .flip_duration(1.0)
                .reduce_motion(true),
        );
        rt.update(|s, _| s.board.set("BERTH 14"));
        drive(&mut rt, 0.1);
        assert!(rt.state.board.settled(), "the board lands at once");
        assert_eq!(info(&rt, "b.0.st.t").text.as_deref(), Some("B"));
        assert_eq!(info(&rt, "b.7.st.t").text.as_deref(), Some("4"));
        assert!(rt.state.board.take_settled(), "the snap reports settled");
    }

    #[test]
    fn a_new_target_mid_run_steers_without_cancelling_the_flap() {
        let mut rt = runtime(SplitFlapBoard::new("A").key("b").flip_duration(0.1));
        rt.update(|s, _| s.board.set("D"));
        drive(&mut rt, 0.15);
        // The tile is mid-run heading for D; retargeting to B lets the flap
        // in progress finish (no cancel), then the drum walks to B.
        rt.update(|s, _| s.board.set("B"));
        drive(&mut rt, 0.05);
        assert!(
            !rt.state.board.settled(),
            "the run keeps going after the retarget"
        );
        drive(&mut rt, 3.0);
        assert!(rt.state.board.settled());
        assert_eq!(info(&rt, "b.0.st.t").text.as_deref(), Some("B"));
        assert_eq!(info(&rt, "b.0.sb.t").text.as_deref(), Some("B"));
    }
}
