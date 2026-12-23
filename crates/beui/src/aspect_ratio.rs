//! The beUI `Aspect Ratio`, ported from React + Motion to a Rune element builder.
//!
//! beUI frames its content with CSS `aspect-ratio` on a `relative w-full
//! min-w-0 overflow-hidden` box and turns Framer's `layout` morph on with the
//! `SPRING_LAYOUT` spring, so a ratio change (16:9 → 1:1 → 9:16 in the docs
//! example) glides instead of snapping. Its `AspectRatioImage` works the cover
//! crop out by hand (`fillWidth = ratio >= width / height`, then `width: 100%`
//! or `height: 100%` for the other side) and rides the same layout projection,
//! so the picture keeps its intrinsic ratio while the frame reshapes and only
//! ever scales uniformly — it crops, never stretches. Rune splits the same job
//! in two. The frame is one box at `width × width / ratio` whose height is
//! bound with [`El::animated_height`] on that spring — the same in-place
//! relayout path the collapsible rides, so rows below glide in lockstep and a
//! mid-flight retarget inherits position and velocity, and under Reduce Motion
//! it lands instantly, which is beUI's `useReducedMotion` branch natively. The
//! picture is [`El::pixels_fit`] with [`SurfaceFit::Fill`] (`object-fit:
//! cover`), re-solved against the morphing box on every frame: where Framer
//! scale-corrects a projected transform, Rune re-crops real layout. One
//! upstream nuance the port has to work around: Rune already glides a
//! container resize that an animated commit caused, on the commit's own motion
//! (its answer to Framer's `layout` prop in general), so a plain height change
//! never snaps — beUI's frame pins its own spring with
//! `transition={{ layout: SPRING_LAYOUT }}`, and the port does the same by
//! binding the height directly, `SPRING_LAYOUT` when `animated` (the default)
//! and [`Anim::INSTANT`] when not, so the off switch lands at once whatever
//! the app's commit motion is. beUI's `w-full min-w-0` maps to the
//! caller-owned `width` knob (its example caps the frame at `max-w-md`; here
//! you pass the width instead of the container deciding), the required `alt`
//! becomes the frame's `role="img"` label, and an empty alt leaves the frame
//! unnamed — a decorative `alt=""` image. beUI throws `RangeError` for a
//! non-finite or non-positive ratio; the builder falls back to a 1:1 frame
//! instead, the way Rust builders in this crate stay total.

use rune::{Anim, Color, El, Pixels, Spring, SurfaceFit, el};

use crate::motion::SPRING_LAYOUT;
use crate::theme::BeuiTheme;

/// Frame width when the caller doesn't pin one. beUI's frame is `w-full`, so
/// this only exists because a Rune builder needs a concrete box.
const DEFAULT_WIDTH: f32 = 320.0;

/// Knobs for [`aspect_ratio`]. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct AspectRatio {
    ratio: f32,
    width: f32,
    animated: bool,
    radius: f32,
    fill: Option<Color>,
    content: Option<El>,
    image: Option<(Pixels, String)>,
    spring: Spring,
}

impl AspectRatio {
    /// A square frame 320 pt wide with beUI's defaults (`ratio = 1`,
    /// `animated = true`, the `SPRING_LAYOUT` morph).
    pub fn new(ratio: f32) -> AspectRatio {
        AspectRatio {
            ratio,
            width: DEFAULT_WIDTH,
            animated: true,
            radius: 0.0,
            fill: None,
            content: None,
            image: None,
            spring: SPRING_LAYOUT,
        }
    }

    /// Width divided by height, for example `16.0 / 9.0`. beUI throws
    /// `RangeError` for anything non-finite or non-positive; this falls back
    /// to a 1:1 frame.
    pub fn ratio(mut self, ratio: f32) -> AspectRatio {
        self.ratio = ratio;
        self
    }

    /// The frame's laid-out width in points (beUI's `w-full` — its example
    /// caps the frame at `max-w-md`, here you pass the width).
    pub fn width(mut self, width: f32) -> AspectRatio {
        self.width = width;
        self
    }

    /// Whether ratio changes morph on the spring (beUI's `animated`;
    /// Reduce Motion always skips movement).
    pub fn animated(mut self, animated: bool) -> AspectRatio {
        self.animated = animated;
        self
    }

    /// Frame corner radius — the paint rounding of the surface plus the clip
    /// that crops the picture inside it (the example passes `borderRadius:
    /// 16`).
    pub fn radius(mut self, radius: f32) -> AspectRatio {
        self.radius = radius;
        self
    }

    /// Surface fill behind the content. `None` keeps beUI's `bg-muted` — the
    /// tone its examples paint the frame with.
    pub fn fill(mut self, fill: Option<Color>) -> AspectRatio {
        self.fill = fill;
        self
    }

    /// Content for the frame's `inset-0` layer (beUI's children). It stretches
    /// with the frame, so it re-lays-out into the moving box on every frame of
    /// the morph. Stacks over [`AspectRatio::image`] as a pinned overlay.
    pub fn content(mut self, content: El) -> AspectRatio {
        self.content = Some(content);
        self
    }

    /// beUI's `AspectRatioImage`: the picture fills the frame cover-cropped
    /// (`object-fit: cover` — the crop re-solves while the frame morphs, so
    /// the image never stretches), and `alt` names the frame. Pass `""` for a
    /// decorative picture; the frame then carries no `img` semantics. beUI's
    /// `width`/`height` props aren't needed — the pixels carry their own size.
    pub fn image(mut self, pixels: &Pixels, alt: impl Into<String>) -> AspectRatio {
        self.image = Some((pixels.clone(), alt.into()));
        self
    }

    /// Overrides the morph spring (beUI's `SPRING_LAYOUT`).
    pub fn spring(mut self, spring: Spring) -> AspectRatio {
        self.spring = spring;
        self
    }
}

/// Renders a beUI aspect-ratio frame. The caller owns the ratio — hand a new
/// one in and the frame springs to its new shape (beUI's controlled `ratio`
/// prop), exactly like the docs example's 16:9 / 1:1 / 9:16 tabs.
///
/// ```rust,ignore
/// aspect_ratio(
///     AspectRatio::new(16.0 / 9.0)
///         .width(448.0)
///         .radius(16.0)
///         .image(&photo, "A lakeside cabin beneath mountains, reflected in the water"),
///     &t,
/// )
/// ```
pub fn aspect_ratio(cfg: AspectRatio, t: &BeuiTheme) -> El {
    let AspectRatio {
        ratio,
        width,
        animated,
        radius,
        fill,
        content,
        image,
        spring,
    } = cfg;
    // beUI throws RangeError for a non-finite or non-positive ratio; the
    // builder falls back to 1:1 instead.
    let ratio = if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        1.0
    };
    let width = if width.is_finite() && width > 0.0 {
        width
    } else {
        DEFAULT_WIDTH
    };
    let height = width / ratio;

    let mut frame = el().key("aspect-frame").w(width);
    // The height is always bound: SPRING_LAYOUT carries the morph (beUI's
    // `transition={{ layout: SPRING_LAYOUT }}`), and the off switch binds the
    // same height at Anim::INSTANT so it lands at once however the app's
    // commit motion is set — a plain height change would still glide on it.
    frame = if animated {
        frame.animated_height(height, spring)
    } else {
        frame.animated_height(height, Anim::INSTANT)
    };
    frame = frame
        // beUI's `overflow-hidden` + the example's `borderRadius`.
        .radius(radius)
        .clip_rounded(radius)
        .fill(fill.unwrap_or(t.control_track));

    match (image, content) {
        // The picture: beUI's AspectRatioImage rides the layout projection so
        // it scales uniformly while the frame reshapes; here the cover fit is
        // re-solved against the real box every frame of the morph.
        (Some((pixels, alt)), content) => {
            frame = frame.child(
                el().key("aspect-image")
                    .w_full()
                    .h_full()
                    .pixels_fit(&pixels, SurfaceFit::Fill),
            );
            if !alt.is_empty() {
                frame = frame.role("img").label(alt);
            }
            if let Some(content) = content {
                // Stacked content pins to the resting box instead of scaling
                // with the morph — Rune moves real layout, so an overlay keeps
                // its resting size while the frame reshapes (the frame clips).
                frame = frame.child(
                    content
                        .key("aspect-content")
                        .absolute(0.0, 0.0)
                        .w(width)
                        .h(height),
                );
            }
        }
        // Plain children: beUI's `absolute inset-0` layer, stretched so it
        // re-lays-out into the moving box on every frame of the morph.
        (None, Some(content)) => {
            frame = frame.child(content.key("aspect-content").w_full().h_full());
        }
        (None, None) => {}
    }

    frame
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, col, el};

    use super::*;
    use crate::theme::theme;
    use crate::{Button, ButtonSize, button};

    /// beUI's docs example alt text.
    const ALT: &str = "A lakeside cabin beneath mountains, reflected in the water";
    /// Frame width the tests pin.
    const W: f32 = 320.0;
    /// The three example ratios and the heights they make at 320 pt wide.
    const R16x9: f32 = 16.0 / 9.0;
    const H16x9: f32 = W / R16x9; // 180
    const H1x1: f32 = W; // 320
    const R9x16: f32 = 9.0 / 16.0;
    const H9x16: f32 = W / R9x16; // 568.89

    /// A small 4:3 stand-in for the example photo (its ratio differs from
    /// every frame ratio, so the cover crop has work to do in each state).
    fn photo() -> Pixels {
        let (w, h) = (320u32, 240u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                let ridge = v > 0.55 + 0.08 * (u * 9.0).sin();
                let px = if ridge {
                    [58.0, 72.0, 100.0]
                } else {
                    [86.0 + 140.0 * v, 124.0 + 110.0 * v, 176.0 + 60.0 * v]
                };
                rgba.extend_from_slice(&[px[0] as u8, px[1] as u8, px[2] as u8, 255]);
            }
        }
        let p = Pixels::new();
        p.set(w, h, rgba);
        p
    }

    #[derive(Default)]
    struct S {
        square: bool,
        portrait: bool,
    }

    /// The example shape-up: the framed picture above a fixed slab, so the
    /// tests can watch the seam move under the frame.
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let ratio = if s.portrait {
            R9x16
        } else if s.square {
            1.0
        } else {
            R16x9
        };
        col().w_full().h_full().fill(t.bg).pt(20.0).child(
            col()
                .w(W + 40.0)
                .gap(8.0)
                .child(
                    button(
                        "square",
                        Button::new().size(ButtonSize::Small),
                        |s: &mut S| {
                            s.square = true;
                            s.portrait = false;
                        },
                        &t,
                    )
                    .key("to-square"),
                )
                .child(
                    button(
                        "portrait",
                        Button::new().size(ButtonSize::Small),
                        |s: &mut S| {
                            s.square = false;
                            s.portrait = true;
                        },
                        &t,
                    )
                    .key("to-portrait"),
                )
                .child(aspect_ratio(
                    AspectRatio::new(ratio)
                        .width(W)
                        .radius(16.0)
                        .image(&photo(), ALT),
                    &t,
                ))
                .child(
                    el().key("below")
                        .w_full()
                        .h(24.0)
                        .radius(6.0)
                        .fill(t.control_track),
                ),
        )
    }

    /// The morph-off build of the same view.
    fn view_instant(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let ratio = if s.square { 1.0 } else { R16x9 };
        col().w_full().h_full().fill(t.bg).pt(20.0).child(
            col()
                .w(W + 40.0)
                .gap(8.0)
                .child(
                    button(
                        "square",
                        Button::new().size(ButtonSize::Small),
                        |s: &mut S| {
                            s.square = true;
                        },
                        &t,
                    )
                    .key("to-square"),
                )
                .child(aspect_ratio(
                    AspectRatio::new(ratio)
                        .width(W)
                        .animated(false)
                        .image(&photo(), ALT),
                    &t,
                )),
        )
    }

    /// A 1:1 frame with an invalid ratio, to watch the fallback.
    fn view_invalid(_: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col()
            .w_full()
            .h_full()
            .fill(t.bg)
            .pt(20.0)
            .child(aspect_ratio(
                AspectRatio::new(f32::NAN).width(-5.0).image(&photo(), ALT),
                &t,
            ))
    }

    /// The content-layer build: a dot centred in the frame, no image.
    fn view_content_layer(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        let ratio = if s.square { 1.0 } else { R16x9 };
        col().w_full().h_full().fill(t.bg).pt(20.0).child(
            col()
                .w(W + 40.0)
                .gap(8.0)
                .child(
                    button(
                        "square",
                        Button::new().size(ButtonSize::Small),
                        |s: &mut S| {
                            s.square = true;
                        },
                        &t,
                    )
                    .key("to-square"),
                )
                .child(aspect_ratio(
                    AspectRatio::new(ratio).width(W).content(
                        el().w_full()
                            .h_full()
                            .center()
                            .child(el().key("dot").size(40.0, 40.0).radius(20.0).fill(t.accent)),
                    ),
                    &t,
                )),
        )
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
        info(rt, key).rect
    }

    fn press(rt: &mut Runtime<S>, key: &str) {
        let box_ = rect(rt, key);
        let (x, y) = (box_[0] + box_[2] / 2.0, box_[1] + box_[3] / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    #[test]
    fn the_frame_holds_width_over_height_and_names_the_picture() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 720.0), env);
        rt.frame(0.0);

        let frame = info(&rt, "aspect-frame");
        assert_eq!(
            frame.role, "img",
            "beUI's required alt becomes the frame's role"
        );
        assert_eq!(frame.label.as_deref(), Some(ALT));
        assert!(
            (frame.rect[2] - W).abs() < 0.5 && (frame.rect[3] - H16x9).abs() < 0.5,
            "320 / (16 / 9) = 180 tall: {:?}",
            frame.rect
        );
        assert!(frame.clips, "overflow-hidden");
        assert!(
            (frame.radius - 16.0).abs() < 0.5,
            "the example's borderRadius: 16"
        );

        let image = info(&rt, "aspect-image");
        assert!(
            (image.rect[0] - frame.rect[0]).abs() < 0.5
                && (image.rect[1] - frame.rect[1]).abs() < 0.5
                && (image.rect[2] - frame.rect[2]).abs() < 0.5
                && (image.rect[3] - frame.rect[3]).abs() < 0.5,
            "the picture fills the frame: {:?} vs {:?}",
            image.rect,
            frame.rect
        );
        assert!(
            (rect(&rt, "below")[1] - (frame.rect[1] + frame.rect[3]) - 8.0).abs() < 0.5,
            "the slab sits right under the frame (the test column's 8 pt gap)"
        );
    }

    #[test]
    fn switching_the_ratio_springs_the_frame_and_the_content_below_follows() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (420.0, 720.0), env);
        rt.frame(0.0);
        let seam_before = rect(&rt, "below")[1];

        press(&mut rt, "to-square");
        rt.frame(1.0 / 60.0);

        let mid = rect(&rt, "aspect-frame")[3];
        assert!(
            mid > H16x9 + 1.0 && mid < H1x1 - 1.0,
            "expected a mid-morph height in ({H16x9}, {H1x1}), got {mid}"
        );
        let seam_mid = rect(&rt, "below")[1];
        assert!(
            seam_mid > seam_before + 1.0 && seam_mid < seam_before + (H1x1 - H16x9),
            "the slab glides with the frame: {seam_before} → {seam_mid}"
        );

        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        let frame = info(&rt, "aspect-frame");
        assert!(
            (frame.rect[3] - H1x1).abs() < 0.5,
            "settles square: {:?}",
            frame.rect
        );
        assert_eq!(frame.role, "img", "the name survives the morph");
        assert!(
            (rect(&rt, "below")[1] - seam_before - (H1x1 - H16x9)).abs() < 0.5,
            "the slab lands exactly one growth lower: {seam_before} → {:?}",
            rect(&rt, "below")
        );
    }

    #[test]
    fn a_mid_flight_ratio_change_reverses_and_lands_on_the_new_target() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S {
                square: true,
                ..S::default()
            },
            view,
            (420.0, 720.0),
            env,
        );
        rt.frame(0.0);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert!((rect(&rt, "aspect-frame")[3] - H1x1).abs() < 0.5);

        press(&mut rt, "to-portrait");
        rt.frame(1.0 / 60.0);
        let mid = rect(&rt, "aspect-frame")[3];
        assert!(
            mid > H1x1 + 1.0 && mid < H9x16 - 1.0,
            "growing toward portrait: {mid}"
        );

        // Reversal: square again mid-flight — the morph keeps easing for a
        // moment before the spring turns it around, but never snaps to either
        // end.
        press(&mut rt, "to-square");
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        let reversed = rect(&rt, "aspect-frame")[3];
        assert!(
            reversed > H1x1 + 1.0 && reversed < H9x16 - 1.0,
            "the reversal stays mid-flight: {mid} → {reversed}"
        );
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert!(
            (rect(&rt, "aspect-frame")[3] - H1x1).abs() < 0.5,
            "lands back at the square"
        );
    }

    #[test]
    fn with_the_morph_off_ratio_changes_land_instantly() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_instant, (420.0, 560.0), env);
        rt.frame(0.0);
        assert!((rect(&rt, "aspect-frame")[3] - H16x9).abs() < 0.5);

        press(&mut rt, "to-square");
        rt.frame(1.0 / 60.0);
        assert!(
            (rect(&rt, "aspect-frame")[3] - H1x1).abs() < 0.5,
            "beUI's animated=false — the new ratio applies at once: {:?}",
            rect(&rt, "aspect-frame")
        );
    }

    #[test]
    fn an_invalid_ratio_falls_back_to_a_square_frame() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_invalid, (420.0, 480.0), env);
        rt.frame(0.0);

        let frame = info(&rt, "aspect-frame");
        assert!(
            (frame.rect[2] - DEFAULT_WIDTH).abs() < 0.5
                && (frame.rect[3] - DEFAULT_WIDTH).abs() < 0.5,
            "NaN ratio and a bogus width fall back to a 320 square: {:?}",
            frame.rect
        );
        assert_eq!(frame.label.as_deref(), Some(ALT));
    }

    #[test]
    fn a_decorative_picture_leaves_no_img_semantics() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            S::default(),
            |_: &S, _: &mut Cx<S>| {
                let t = theme(false);
                col()
                    .w_full()
                    .h_full()
                    .fill(t.bg)
                    .pt(20.0)
                    .child(aspect_ratio(
                        AspectRatio::new(1.0).width(W).image(&photo(), ""),
                        &t,
                    ))
            },
            (420.0, 480.0),
            env,
        );
        rt.frame(0.0);

        let frame = info(&rt, "aspect-frame");
        assert_ne!(frame.role, "img", "alt=\"\" is decorative: no img role");
        assert_eq!(frame.label, None);
        assert!((frame.rect[3] - W).abs() < 0.5, "square frame stands");
    }

    #[test]
    fn the_content_layer_stretches_with_the_frame() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view_content_layer, (420.0, 560.0), env);
        rt.frame(0.0);

        let frame = info(&rt, "aspect-frame");
        assert_ne!(frame.role, "img", "no image, no img role");
        let layer = info(&rt, "aspect-content");
        assert!(
            (layer.rect[0] - frame.rect[0]).abs() < 0.5
                && (layer.rect[2] - frame.rect[2]).abs() < 0.5,
            "the layer owns the frame's box"
        );
        let dot = rect(&rt, "dot");
        let cx = frame.rect[0] + frame.rect[2] / 2.0;
        let cy = frame.rect[1] + frame.rect[3] / 2.0;
        assert!(
            ((dot[0] + dot[2] / 2.0) - cx).abs() < 0.5
                && ((dot[1] + dot[3] / 2.0) - cy).abs() < 0.5,
            "the dot rides the frame's centre"
        );

        // Square: the layer and its centred dot follow the taller box.
        press(&mut rt, "to-square");
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        let frame = rect(&rt, "aspect-frame");
        let dot = rect(&rt, "dot");
        let cy = frame[1] + frame[3] / 2.0;
        assert!(
            (frame[3] - H1x1).abs() < 0.5 && ((dot[1] + dot[3] / 2.0) - cy).abs() < 0.5,
            "the dot still rides the frame's centre at 320 tall"
        );
    }
}
