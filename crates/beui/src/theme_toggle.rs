//! The beUI `Theme Toggle`, ported from React + Motion to a Rune element builder.
//!
//! beUI's toggle is a circular icon button whose sun and moon swap with the
//! ActionSwap blur animation — the outgoing glyph blurs out (2 px, shrinking
//! to 0.96) over a 0.16 s ease-out while the incoming one lands on the
//! `SPRING_SWAP` spring from 0.9 and a 2 px blur — and the press repaints the
//! whole page through the View Transition API: a clip-path rectangle, circle
//! or blinds reveal plays over the old snapshot while the new theme renders
//! underneath.
//!
//! Rune splits the job the same way. The icon swap maps one-to-one: the two
//! glyphs are keyed children of a fixed slot, the incoming one arrives through
//! an insertion transition (blur 2 px, scale 0.9, fade, on the
//! [`SPRING_SWAP`] spring) and the outgoing one plays a child exit (blur
//! 2 px, scale 0.96, fade, 0.16 s ease-out), which is beUI's `ActionSwapIcon`
//! with `animation="blur"` verbatim. The page repaint is where the frameworks
//! differ in mechanism and agree in effect: beUI snapshots the old page and
//! clip-path reveals the new one, while a Rune theme flip re-resolves every
//! token at once and each element springs its fill, border, corners and text
//! to the new scheme on its own motion spring — the whole window cross-fades
//! with no snapshot, so the port needs no View Transition at all. That also
//! puts beUI's four reveal shapes (rectangle, circle, circle-blur, blinds)
//! outside a component: they are browser-API choreography over a window
//! snapshot, and their Rune-native counterpart is the colour spring the
//! caller's tree already plays. The glyphs themselves are rebuilt from discs,
//! a ring and rotated rays so nothing depends on font icons (beUI's lucide
//! `Sun` and `Moon`), and the `sr` labels swap with the state ("Switch to
//! dark mode" / "Switch to light mode"). Reduce Motion lands everything at
//! once, which is beUI's `useReducedMotion` branch natively.

use std::rc::Rc;

use rune::{Curve, Easing, El, Transition, el};

use crate::motion::SPRING_SWAP;
use crate::theme::BeuiTheme;

/// The icon slot is 20 pt (the example's `h-5 w-5`); the button wraps it in
/// `p-2.5` for a 40 pt circle.
const SLOT: f32 = 20.0;
const BUTTON: f32 = 40.0;

/// ActionSwap blur swap: 2 px of blur on both sides (beUI's `SWAP_BLUR`).
const SWAP_BLUR: f32 = 2.0;
/// The incoming glyph starts at 0.9 (beUI's blur `initial.scale`).
const SWAP_IN_SCALE: f32 = 0.9;
/// The outgoing glyph shrinks to 0.96 (beUI's blur `exit.scale`).
const SWAP_OUT_SCALE: f32 = 0.96;
/// The outgoing glyph leaves over `0.16s ease-out` (beUI's
/// `BLUR_EXIT_TRANSITION`).
const SWAP_EXIT: Curve = Curve::Tween {
    duration: 0.16,
    easing: Easing::EASE_OUT,
};

/// Sun geometry: a ring at the centre with eight rays at 45° steps
/// (lucide's `Sun`), all inside the 20 pt slot.
const SUN_RING: f32 = 9.0;
const SUN_RAY_W: f32 = 1.6;
const SUN_RAY_H: f32 = 3.2;
const SUN_RAY_R: f32 = 7.75;

/// Moon geometry: a full disc veiled by a disc of the button's own fill
/// offset to the top-right, leaving a crescent open that way (lucide's
/// `Moon`).
const MOON_DISC: f32 = 16.0;
const MOON_BITE: f32 = 13.6;
const MOON_BITE_DX: f32 = 5.2;
const MOON_BITE_DY: f32 = -5.2;

/// Knobs for [`theme_toggle`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct ThemeToggle {
    /// Whether the page is currently dark — the caller owns the theme, the
    /// toggle only asks (beUI's `resolvedTheme` via `next-themes`).
    dark: bool,
    /// Accessible name while light (beUI's `labels.switchToDark`).
    label_to_dark: String,
    /// Accessible name while dark (beUI's `labels.switchToLight`).
    label_to_light: String,
}

impl Default for ThemeToggle {
    fn default() -> Self {
        ThemeToggle {
            dark: false,
            label_to_dark: "Switch to dark mode".into(),
            label_to_light: "Switch to light mode".into(),
        }
    }
}

impl ThemeToggle {
    /// A toggle for a currently-light page.
    pub fn new() -> ThemeToggle {
        ThemeToggle::default()
    }

    /// Whether the page is currently dark (beUI's `resolvedTheme`).
    pub fn dark(mut self, dark: bool) -> ThemeToggle {
        self.dark = dark;
        self
    }

    /// Sets the accessible name shown while light (beUI's
    /// `labels.switchToDark`).
    pub fn label_to_dark(mut self, label: impl Into<String>) -> ThemeToggle {
        self.label_to_dark = label.into();
        self
    }

    /// Sets the accessible name shown while dark (beUI's
    /// `labels.switchToLight`).
    pub fn label_to_light(mut self, label: impl Into<String>) -> ThemeToggle {
        self.label_to_light = label.into();
        self
    }
}

/// Renders a beUI theme toggle. The caller owns the theme — `on_toggle` flips
/// it, and every colour in the tree springs to the new scheme on Rune's
/// motion springs, the whole-page repaint beUI plays through the View
/// Transition API.
///
/// ```rust,ignore
/// theme_toggle(ThemeToggle::new().dark(s.dark), |s: &mut App| s.dark = !s.dark, &t)
/// ```
pub fn theme_toggle<S: 'static>(
    cfg: ThemeToggle,
    on_toggle: impl Fn(&mut S) + 'static,
    t: &BeuiTheme,
) -> El {
    let ThemeToggle {
        dark,
        label_to_dark,
        label_to_light,
    } = cfg;
    let on_toggle = Rc::new(on_toggle);

    // The blur swap: the incoming glyph arrives blurred, small and faint on
    // beUI's SPRING_SWAP spring; the outgoing one blurs out over 0.16 s.
    let swap_in = Transition::blur(SWAP_BLUR).combined(Transition::scale(SWAP_IN_SCALE));
    let swap_out = Transition::blur(SWAP_BLUR).combined(Transition::scale(SWAP_OUT_SCALE));

    let glyph = if dark {
        sun(t)
            .key("theme-toggle-icon-sun")
            .transition(swap_in)
            .transition_motion(SPRING_SWAP, SWAP_EXIT)
    } else {
        moon(t)
            .key("theme-toggle-icon-moon")
            .transition(swap_in)
            .transition_motion(SPRING_SWAP, SWAP_EXIT)
    };

    el().key("theme-toggle")
        .role("button")
        .label(if dark { label_to_light } else { label_to_dark })
        .size(BUTTON, BUTTON)
        .radius(BUTTON / 2.0)
        .clip_rounded(BUTTON / 2.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .hover_fill(t.hover)
        .press_fill(t.press)
        .press_scale(0.94)
        .focusable(true)
        .center()
        .child(
            el().key("theme-toggle-slot")
                .a11y_hidden()
                .size(SLOT, SLOT)
                .center()
                // The outgoing glyph blurs out in place, overlapping the
                // landing one like beUI's AnimatePresence crossfade.
                .child_exit(swap_out)
                .child_exit_motion(SWAP_EXIT)
                .child(glyph),
        )
        .on_press(move |s: &mut S| on_toggle(s))
}

/// The sun: a ring with eight rotated rays, rebuilt from bars so no font
/// icon is involved.
fn sun(t: &BeuiTheme) -> El {
    let color = t.text;
    let mut sun = el().size(SLOT, SLOT).child(
        el().key("sun-ring")
            .absolute((SLOT - SUN_RING) / 2.0, (SLOT - SUN_RING) / 2.0)
            .size(SUN_RING, SUN_RING)
            .radius(SUN_RING / 2.0)
            .border(1.6, color),
    );
    for k in 0..8u32 {
        let angle = k as f32 * std::f32::consts::FRAC_PI_4;
        let cx = SLOT / 2.0 + SUN_RAY_R * angle.sin();
        let cy = SLOT / 2.0 - SUN_RAY_R * angle.cos();
        sun = sun.child(
            el().key(format!("sun-ray-{k}"))
                .absolute(cx - SUN_RAY_W / 2.0, cy - SUN_RAY_H / 2.0)
                .size(SUN_RAY_W, SUN_RAY_H)
                .radius(SUN_RAY_W / 2.0)
                .fill(color)
                .rotate(angle),
        );
    }
    sun
}

/// The moon: a full disc veiled by a disc of the button's own fill, offset
/// to the top-right so a crescent stays open that way.
fn moon(t: &BeuiTheme) -> El {
    el().size(SLOT, SLOT)
        .child(
            el().key("moon-disc")
                .absolute((SLOT - MOON_DISC) / 2.0, (SLOT - MOON_DISC) / 2.0)
                .size(MOON_DISC, MOON_DISC)
                .radius(MOON_DISC / 2.0)
                .fill(t.text),
        )
        .child(
            el().key("moon-bite")
                .absolute(
                    SLOT / 2.0 + MOON_BITE_DX - MOON_BITE / 2.0,
                    SLOT / 2.0 + MOON_BITE_DY - MOON_BITE / 2.0,
                )
                .size(MOON_BITE, MOON_BITE)
                .radius(MOON_BITE / 2.0)
                .fill(t.bg),
        )
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col};

    use super::*;
    use crate::theme::theme;

    #[derive(Default)]
    struct S {
        dark: bool,
        toggles: u32,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(s.dark);
        col()
            .w_full()
            .h_full()
            .fill(t.bg)
            .center()
            .child(theme_toggle(
                ThemeToggle::new().dark(s.dark),
                |s: &mut S| {
                    s.dark = !s.dark;
                    s.toggles += 1;
                },
                &t,
            ))
            .child(
                el().key("slab")
                    .size(80.0, 40.0)
                    .radius(8.0)
                    .fill(t.card)
                    .border(1.0, t.card_border),
            )
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn press(rt: &mut Runtime<S>) {
        let b = info(rt, "theme-toggle").rect;
        let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    fn settle(rt: &mut Runtime<S>) {
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
            if !rt.animating {
                break;
            }
        }
    }

    #[test]
    fn the_toggle_rows_a_circle_button_with_the_moon_while_light() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);

        let toggle = info(&rt, "theme-toggle");
        assert_eq!(toggle.role, "button");
        assert_eq!(
            toggle.label.as_deref(),
            Some("Switch to dark mode"),
            "a light page offers to go dark"
        );
        assert!(
            (toggle.rect[2] - BUTTON).abs() < 0.5 && (toggle.rect[3] - BUTTON).abs() < 0.5,
            "40 pt circle: {:?}",
            toggle.rect
        );
        assert!((toggle.radius - BUTTON / 2.0).abs() < 0.5, "round");

        // The moon is two discs; the sun is nowhere.
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("moon-disc"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("moon-bite"))
        );
        assert!(
            rt.elements()
                .iter()
                .all(|e| e.key.as_deref() != Some("sun-ring"))
        );

        // The bite is a disc of the button's own fill, so the crescent reads.
        let disc = info(&rt, "moon-disc");
        assert_eq!(
            disc.fill,
            theme(false).text,
            "the crescent body is the text tone"
        );
    }

    #[test]
    fn pressing_flips_the_theme_swaps_the_glyphs_with_blur_and_renames_the_button() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);

        press(&mut rt);
        rt.frame(1.0 / 60.0);

        assert!(rt.state.dark, "the press flips the caller's theme");
        assert_eq!(rt.state.toggles, 1);
        assert_eq!(
            info(&rt, "theme-toggle").label.as_deref(),
            Some("Switch to light mode"),
            "a dark page offers to go light"
        );

        // The sun is landing (still faint mid-swap); the moon is blurring out
        // in place, playing its child exit.
        let sun_opacity = info(&rt, "theme-toggle-icon-sun").opacity;
        assert!(
            sun_opacity < 1.0 && sun_opacity > 0.0,
            "the sun is mid-landing: {sun_opacity}"
        );
        let moon = info(&rt, "theme-toggle-icon-moon");
        assert!(moon.exiting, "the moon is playing its exit");
        assert!(
            moon.opacity < 1.0 && moon.blur > 0.0,
            "the moon blurs out: opacity {}, blur {}",
            moon.opacity,
            moon.blur
        );

        settle(&mut rt);
        assert!(
            rt.elements()
                .iter()
                .all(|e| e.key.as_deref() != Some("theme-toggle-icon-moon")),
            "the moon unmounts after the swap"
        );
        assert!(
            (info(&rt, "theme-toggle-icon-sun").opacity - 1.0).abs() < 0.01,
            "the sun settles sharp"
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("sun-ring"))
        );
        assert_eq!(
            rt.elements()
                .iter()
                .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("sun-ray")))
                .count(),
            8,
            "eight rays around the ring"
        );

        // The page repainted: the slab's authored fill resolved to the dark
        // card tone once settled.
        assert_eq!(
            info(&rt, "slab").fill,
            theme(true).card,
            "the slab wears the dark card"
        );
    }

    #[test]
    fn pressing_again_returns_to_light() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                dark: true,
                ..S::default()
            },
            view,
            (320.0, 200.0),
            env,
        );
        rt.frame(0.0);
        settle(&mut rt);

        assert_eq!(
            info(&rt, "theme-toggle").label.as_deref(),
            Some("Switch to light mode"),
            "starts dark"
        );
        press(&mut rt);
        settle(&mut rt);

        assert!(!rt.state.dark);
        assert_eq!(rt.state.toggles, 1);
        assert_eq!(
            info(&rt, "theme-toggle").label.as_deref(),
            Some("Switch to dark mode")
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("moon-disc"))
        );
        assert!(
            rt.elements()
                .iter()
                .all(|e| e.key.as_deref() != Some("sun-ring"))
        );
        assert_eq!(info(&rt, "slab").fill, theme(false).card);
    }
}
