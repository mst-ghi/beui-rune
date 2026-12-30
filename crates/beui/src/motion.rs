//! beUI's motion language expressed with Rune springs.
//!
//! Rune's [`Spring`] uses the same perceptual model as Motion.dev / Framer Motion
//! (`duration` = perceptual duration in seconds, `bounce` = overshoot in `-1..1`),
//! so Framer transitions translate almost 1:1. Rune additionally provides
//! `Spring::from_motion` for values taken straight from a Motion.dev spec, plus
//! built-in presets such as `motion::SNAPPY`.

use rune::Spring;

/// Framer `{ duration: 0.2, bounce: 0 }` — hovers, presses, small state flips.
pub const QUICK: Spring = Spring::new(0.2, 0.0);

/// Framer `{ duration: 0.35, bounce: 0.2 }` — the default interactive beUI spring.
pub const SPRINGY: Spring = Spring::new(0.35, 0.2);

/// Framer `{ duration: 0.5, bounce: 0.4 }` — playful reveals and pop-ins.
pub const BOUNCY: Spring = Spring::new(0.5, 0.4);

/// Framer `{ duration: 0.7, bounce: 0 }` — large surfaces gliding into place.
pub const SMOOTH: Spring = Spring::new(0.7, 0.0);

/// beUI's `SPRING_LAYOUT` (lib/ease.ts: stiffness 360 / damping 32 / mass 0.6 —
/// sliding pills, indicators and collapsible panels) resolved to Rune's
/// perceptual spring: ω = √(k/m) = √600 rad/s, ζ = c / 2√(km) ≈ 1.0887
/// (slightly overdamped), duration 2π/ω ≈ 0.2565 s, bounce 1/ζ − 1 ≈ −0.0814.
pub const SPRING_LAYOUT: Spring = Spring::new(0.2565, -0.0814);

/// beUI's `SPRING_SWAP` (lib/ease.ts: stiffness 460 / damping 30 / mass 0.55 —
/// content swaps: label and icon slots trading places inside a control)
/// resolved to Rune's perceptual spring: ω = √(k/m) = √(460/0.55) ≈ 28.92
/// rad/s, ζ = c / 2√(km) ≈ 0.943 (lightly underdamped), duration 2π/ω ≈
/// 0.2172 s, bounce 1/ζ − 1 ≈ 0.0604.
pub const SPRING_SWAP: Spring = Spring::new(0.2172, 0.0604);

/// beUI's `SPRING_PRESS` (lib/ease.ts: stiffness 500 / damping 30 / mass 0.6 —
/// press feedback on buttons and other tappable surfaces) resolved to Rune's
/// perceptual spring: ω = √(k/m) = √(500/0.6) ≈ 28.8675 rad/s, ζ = c / 2√(km)
/// = 30 / (2√300) ≈ 0.8660, duration 2π/(ω·√(1−ζ²)) ≈ 0.4353 s, bounce
/// 1/ζ − 1 ≈ 0.1547.
pub const SPRING_PRESS: Spring = Spring::new(0.4353, 0.1547);

/// beUI's TextReveal rise spring (`components/motion/text-reveal.tsx`:
/// stiffness 140 / damping 26 / mass 1.2 — "slower and heavier than the UI
/// springs on purpose: a headline reveal should drift in over a beat, not
/// snap like a control") resolved to Rune's perceptual spring:
/// ω = √(k/m) = √(140/1.2) ≈ 10.8012 rad/s, ζ = c / 2√(km) ≈ 1.0030
/// (critically damped, no overshoot by design), duration 2π/ω ≈ 0.5817 s,
/// bounce 1/ζ − 1 ≈ −0.0030.
pub const SPRING_REVEAL: Spring = Spring::new(0.5817, -0.0030);

/// beUI's `SPRING_MOUSE` (lib/ease.ts: stiffness 200 / damping 15 / mass 0.3 —
/// the collection's decorative-mouse-tracking token, consumed via `useSpring`
/// as a continuous follow whose target re-sets on every mousemove and which
/// "never rebounds off an end") resolved to Rune's perceptual spring:
/// ω = √(k/m) = √(200/0.3) ≈ 25.8199 rad/s, ζ = c / 2√(km) ≈ 0.9682 — as
/// lightly underdamped as `SPRING_SWAP` (ζ ≈ 0.943), so it resolves by the
/// undamped period: the damped-period formula doubles as ζ → 1 (≈ 0.9734 s)
/// and would read as sluggish pointer tracking, while the physical settle is
/// 4/(ζω) ≈ 0.16 s. Duration 2π/ω ≈ 0.2433 s, bounce 1/ζ − 1 ≈ 0.0328.
pub const SPRING_MOUSE: Spring = Spring::new(0.2433, 0.0328);

/// beUI's `SPRING_GLIDE` (lib/ease.ts: stiffness 700 / damping 50 / mass 0.5 —
/// "dragged handles and fills (sliders)": the critically-damped-feeling
/// `useSpring` follow whose value trails the pointer butterily and never
/// rebounds off an end) resolved to Rune's perceptual spring: ω = √(k/m) =
/// √1400 ≈ 37.4166 rad/s, ζ = c / 2√(km) ≈ 1.3363 (overdamped — the
/// no-rebound read by construction), duration 2π/ω ≈ 0.1679 s, bounce
/// 1/ζ − 1 ≈ −0.2517, resolved by the undamped period like `SPRING_LAYOUT`.
pub const SPRING_GLIDE: Spring = Spring::new(0.1679, -0.2517);

/// beUI's soft scroll follow (scroll-progress.tsx's `PROGRESS_SPRING` and
/// parallax.tsx's `PARALLAX_SPRING` — the same constant twice: stiffness 120 /
/// damping 30 / mass 0.6, "looser than the UI springs in lib/ease.ts on
/// purpose" so a scroll-driven indicator or drift trails the wheel smoothly
/// instead of snapping) resolved to Rune's perceptual spring: ω = √(k/m) =
/// √200 ≈ 14.1421 rad/s, ζ = c / 2√(km) = 30 / (2√72) ≈ 1.7678 (overdamped —
/// heavier than `SPRING_GLIDE`, the deliberate slow-lag read), duration
/// 2π/ω ≈ 0.4443 s, bounce 1/ζ − 1 ≈ −0.4343, resolved by the undamped
/// period like `SPRING_LAYOUT`.
pub const SPRING_SCROLL: Spring = Spring::new(0.4443, -0.4344);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_springs() {
        for (name, s) in [
            ("QUICK", QUICK),
            ("SPRINGY", SPRINGY),
            ("BOUNCY", BOUNCY),
            ("SMOOTH", SMOOTH),
            ("SPRING_LAYOUT", SPRING_LAYOUT),
            ("SPRING_SWAP", SPRING_SWAP),
            ("SPRING_REVEAL", SPRING_REVEAL),
            ("SPRING_PRESS", SPRING_PRESS),
            ("SPRING_MOUSE", SPRING_MOUSE),
            ("SPRING_GLIDE", SPRING_GLIDE),
            ("SPRING_SCROLL", SPRING_SCROLL),
        ] {
            assert!(s.duration > 0.0, "{name} duration must be positive");
            assert!(
                (-1.0..1.0).contains(&s.bounce),
                "{name} bounce out of range"
            );
        }
    }
}
