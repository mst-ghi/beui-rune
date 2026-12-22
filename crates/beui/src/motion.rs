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
        ] {
            assert!(s.duration > 0.0, "{name} duration must be positive");
            assert!(
                (-1.0..1.0).contains(&s.bounce),
                "{name} bounce out of range"
            );
        }
    }
}
