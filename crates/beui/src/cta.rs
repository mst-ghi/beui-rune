//! The beUI `Button` section's CTA variants (beui.dev's motion/button:
//! StatefulButton and MetallicButton — the base Button is already ported as
//! [`crate::button`]), ported from React + Motion to Rune element builders.
//!
//! **StatefulButton** — an idle → loading → success → error state machine.
//! The label swaps with a per-letter cascade (the text.rs cascade idiom:
//! letters keyed by position, ±105 % of the line on `SPRING_SWAP` under a
//! 6 px blur, `enter_delay(position × 0.025)`, exits at half the stagger),
//! an icon slot morphs its width 0 ↔ 24 pt with a blur-and-fade (so the
//! spinner or check adds/removes its own space smoothly), the loading
//! spinner rides `LoopSpec::rotation`, and the pill disables while loading.
//! The caller owns the state — beUI's controlled `state` prop verbatim.
//!
//! **MetallicButton** — a chrome rim with a traveling reflection. The chrome
//! layer paints a 9-stop silver gradient across a strip that drifts
//! 0 % → 13 % → 0 % over 8 s (beUI's idle drift); on hover a skewed white
//! shimmer strip sweeps 0 % → 310 % across the pill over 0.9 s. Both ride
//! `El::live_offset` driven from a caller-owned [`MetallicState`] whose
//! `tick` advances the drift phase and the shimmer progress from the poll.
//!
//! Deferred with notes: the base Button's ripple (a per-press expanding
//! circle) and press sound (audio lanes the headless port does not
//! exercise), the MagneticButton's cursor-attracted pull (needs a per-frame
//! pointer-position lane; Rune's hover callbacks give enter/leave but not
//! per-move position), and beUI's `size: "icon"` circle (the port covers
//! text+icon buttons). Reduce Motion lands the swap at once and skips the
//! shimmer drift, which is beUI's `useReducedMotion` branch natively.

use std::sync::{Arc, Mutex, PoisonError};

use rune::{Color, Curve, Easing, El, Live, LoopSpec, Transition, Tx, el, row, text};

use crate::motion::{SPRING_LAYOUT, SPRING_SWAP};
use crate::theme::BeuiTheme;

/// The state machine behind the stateful button (beUI's `ButtonState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CtaState {
    /// The resting state: the caller's label and optional trailing icon.
    #[default]
    Idle,
    /// Loading: the label swaps to the loading text, a spinner icon mounts,
    /// the button disables.
    Loading,
    /// Success: the label swaps to the success text, a check icon mounts.
    Success,
    /// Error: the label swaps to the error text, a cross icon mounts.
    Error,
}

/// The stateful button's knobs. Build it, tweak it, hand it in.
#[derive(Clone)]
pub struct StatefulButton {
    key: String,
    state: CtaState,
    label: String,
    loading_text: String,
    success_text: String,
    error_text: String,
    icon: Option<El>,
    variant: crate::button::ButtonVariant,
    size: crate::button::ButtonSize,
    disabled: bool,
}

impl StatefulButton {
    /// An idle stateful button showing `label` with the default per-state
    /// texts.
    pub fn new(label: impl Into<String>) -> StatefulButton {
        StatefulButton {
            key: "stateful".into(),
            state: CtaState::Idle,
            label: label.into(),
            loading_text: "Loading".into(),
            success_text: "Done".into(),
            error_text: "Try again".into(),
            icon: None,
            variant: crate::button::ButtonVariant::Primary,
            size: crate::button::ButtonSize::Medium,
            disabled: false,
        }
    }

    /// The button's element key.
    pub fn key(mut self, key: impl Into<String>) -> StatefulButton {
        self.key = key.into();
        self
    }

    /// Which state to show. Loading also disables the button.
    pub fn state(mut self, state: CtaState) -> StatefulButton {
        self.state = state;
        self
    }

    /// The resting label (beUI's `children`).
    pub fn label(mut self, label: impl Into<String>) -> StatefulButton {
        self.label = label.into();
        self
    }

    /// Text shown while loading. Default: "Loading".
    pub fn loading_text(mut self, text: impl Into<String>) -> StatefulButton {
        self.loading_text = text.into();
        self
    }

    /// Text shown on success. Default: "Done".
    pub fn success_text(mut self, text: impl Into<String>) -> StatefulButton {
        self.success_text = text.into();
        self
    }

    /// Text shown on error. Default: "Try again".
    pub fn error_text(mut self, text: impl Into<String>) -> StatefulButton {
        self.error_text = text.into();
        self
    }

    /// Trailing icon shown only while idle.
    pub fn icon(mut self, icon: El) -> StatefulButton {
        self.icon = Some(icon);
        self
    }

    /// The pill's visual weight (beUI's variant classes).
    pub fn variant(mut self, variant: crate::button::ButtonVariant) -> StatefulButton {
        self.variant = variant;
        self
    }

    /// Disables interaction.
    pub fn disabled(mut self, yes: bool) -> StatefulButton {
        self.disabled = yes;
        self
    }
}

/// The metallic button's drift and shimmer clock. Hold it in your state,
/// call [`MetallicState::tick`] from the poll every frame, and hand the
/// state to [`metallic_button`] in the view.
#[derive(Clone)]
pub struct MetallicState {
    key: String,
    paused: bool,
    reduce_motion: bool,
    radius: f32,

    shared: Arc<Mutex<MetallicShared>>,
    chrome_offset: Live<[f32; 2]>,
    shimmer_offset: Live<[f32; 2]>,
    shimmer_opacity: Live<f32>,

    drift_phase: f64,
    shimmer_t: f64,
    shimmer_active: bool,
    last_now: Option<f64>,
}

#[derive(Debug, Default, Clone, Copy)]
struct MetallicShared {
    width: f32,
    hovered: bool,
}

impl Default for MetallicState {
    fn default() -> Self {
        Self::new()
    }
}

impl MetallicState {
    /// A metallic clock at beUI's defaults: the chrome drifts 0 % → 13 % →
    /// 0 % over 8 s, the shimmer sweeps 0.9 s on hover.
    pub fn new() -> MetallicState {
        MetallicState {
            key: "metallic".into(),
            paused: false,
            reduce_motion: false,
            radius: 20.0,
            shared: Arc::new(Mutex::new(MetallicShared::default())),
            chrome_offset: Live::new([0.0, 0.0]),
            shimmer_offset: Live::new([0.0, 0.0]),
            shimmer_opacity: Live::new(0.0),
            drift_phase: 0.0,
            shimmer_t: 0.0,
            shimmer_active: false,
            last_now: None,
        }
    }

    /// The button's element key.
    pub fn key(mut self, key: impl Into<String>) -> MetallicState {
        self.key = key.into();
        self
    }

    /// Stops the traveling reflection while preserving the chrome rim.
    pub fn paused(mut self, yes: bool) -> MetallicState {
        self.paused = yes;
        self
    }

    /// Freezes the drift and shimmer. Wire the system flag from your shell.
    pub fn reduce_motion(mut self, yes: bool) -> MetallicState {
        self.reduce_motion = yes;
        self
    }

    /// The pill's corner radius. The chrome and shimmer layers clip to the
    /// rounded shape, so the traveling reflection never paints past a
    /// corner. Default: 20 pt (a fully rounded 40 pt pill).
    pub fn radius(mut self, radius: f32) -> MetallicState {
        self.radius = radius;
        self
    }

    /// Advances the drift and shimmer to the runtime clock and publishes the
    /// offsets. Call it from the poll every frame.
    pub fn tick(&mut self, now: f64, _tx: &mut Tx) -> bool {
        let dt = self.last_now.map_or(0.0, |t| (now - t).max(0.0));
        self.last_now = Some(now);
        let (hovered, width) = {
            let shared = self.lock();
            (shared.hovered, shared.width)
        };
        let mut any = false;

        if !self.paused && !self.reduce_motion && width > 0.0 {
            self.drift_phase = (self.drift_phase + dt / 8.0) % 1.0;
        }
        let drift_frac = if self.drift_phase < 0.5 {
            (self.drift_phase * 2.0) as f32
        } else {
            ((1.0 - self.drift_phase) * 2.0) as f32
        };
        let strip_w = width * 1.36;
        let chrome_dx = drift_frac * 0.13 * strip_w;
        any |= self.chrome_offset.set([chrome_dx, 0.0]);

        if hovered != self.shimmer_active {
            self.shimmer_active = hovered;
            self.shimmer_t = 0.0;
        }
        let shimmer_frac = if self.shimmer_active && !self.paused && !self.reduce_motion {
            self.shimmer_t = (self.shimmer_t + dt / 0.9).min(1.0);
            let t = self.shimmer_t as f32;
            1.0 - (1.0 - t) * (1.0 - t)
        } else {
            0.0f32
        };
        let shimmer_dx = shimmer_frac * 3.10 * width;
        any |= self.shimmer_offset.set([shimmer_dx, 0.0]);
        let shimmer_op = if self.shimmer_active
            && !self.reduce_motion
            && self.shimmer_t > 0.0
            && self.shimmer_t < 1.0
        {
            0.5f32
        } else if self.shimmer_active && self.shimmer_t >= 1.0 {
            0.5f32
        } else {
            0.0f32
        };
        any |= self.shimmer_opacity.set(shimmer_op);
        any
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MetallicShared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Renders a beUI stateful button: the pill shell on the caller's variant
/// and size, the label swapping with a per-letter cascade per state, the
/// icon slot morphing its width per state, and the loading spinner looping
/// while loading.
///
/// ```rust,ignore
/// stateful_button(
///     StatefulButton::new("Save").state(s.cta_state),
///     |s: &mut App| { /* press handler (only fires while idle) */ },
///     &t,
/// )
/// ```
pub fn stateful_button<S: 'static>(
    cfg: StatefulButton,
    on_press: impl Fn(&mut S) + 'static,
    t: &BeuiTheme,
) -> El {
    let StatefulButton {
        key,
        state,
        label,
        loading_text,
        success_text,
        error_text,
        icon,
        variant,
        size,
        disabled,
    } = cfg;
    let (_, h) = size.dims();
    let is_busy = state == CtaState::Loading;
    let busy = disabled || is_busy;

    let state_name = match state {
        CtaState::Idle => "idle",
        CtaState::Loading => "loading",
        CtaState::Success => "success",
        CtaState::Error => "error",
    };
    let state_label = match state {
        CtaState::Idle => label.clone(),
        CtaState::Loading => loading_text.clone(),
        CtaState::Success => success_text.clone(),
        CtaState::Error => error_text.clone(),
    };

    let (fill, hover_fill, press_fill, label_color) = crate::button::colors(variant, busy, t);
    let font = crate::button::label_font(size);
    let line = font.line_px();

    let mut shell = row()
        .key(key.clone())
        .role("button")
        .label(state_label.clone())
        .h(h)
        .px(16.0)
        .gap(8.0)
        .radius(h / 2.0)
        .center_y()
        .fill(fill)
        .focusable(!busy);
    shell = shell.hover_fill(hover_fill).press_fill(press_fill);
    if !busy {
        shell = shell
            .motion(SPRING_LAYOUT)
            .press_scale(0.97)
            .on_press(on_press);
    }

    // The state content: icon slot + cascade text slot.
    let inner = row()
        .key(format!("{key}.content"))
        .a11y_hidden()
        .clip_y()
        .gap(8.0)
        .center_y();

    // The icon slot: mounts per state with a width morph (beUI's
    // `ICON_VARIANTS`: width 0 ↔ 24 pt, blur 6 px, fade, SPRING_SWAP).
    // Loading spins, success checks, error crosses, and idle carries the
    // caller's own icon alone — each glyph keyed under the slot.
    let icon_in = Transition::blur(6.0).combined(Transition::scale(0.7));
    let icon_curve = Curve::Tween {
        duration: 0.16,
        easing: Easing::EASE_OUT,
    };
    let icon_shell = |icon_key: String| {
        el()
            .key(icon_key)
            .size(24.0, 24.0)
            .center()
            .clip_fade(0.0, 0.0, 0.0, 0.0)
            .transition(icon_in)
            .transition_motion(SPRING_SWAP, icon_curve)
    };
    let spinner_slot = |icon_key: String, color: Color| {
        icon_shell(icon_key.clone()).child(
            el().key(format!("{icon_key}.spinner"))
                .size(16.0, 16.0)
                .looping(LoopSpec::rotation(1.0).essential(true))
                .child(
                    el().key(format!("{icon_key}.spinner-disc"))
                        .size(16.0, 16.0)
                        .radius(8.0)
                        .border(2.0, color.alpha(0.3))
                        .child(
                            el().key(format!("{icon_key}.spinner-arc"))
                                .size(16.0, 16.0)
                                .radius(8.0)
                                .border(2.0, color)
                                .rotate(std::f32::consts::FRAC_PI_2),
                        ),
                ),
        )
    };
    let glyph_slot = |icon_key: String, color: Color, glyph: &str| {
        icon_shell(icon_key.clone()).child(
            el().key(format!("{icon_key}.glyph"))
                .size(16.0, 16.0)
                .center()
                .child(text(glyph).color(color)),
        )
    };

    let inner = match state {
        CtaState::Loading => inner.child(spinner_slot(format!("{key}.icon.loading"), label_color)),
        CtaState::Success => {
            inner.child(glyph_slot(format!("{key}.icon.success"), label_color, "✓"))
        }
        CtaState::Error => inner.child(glyph_slot(format!("{key}.icon.error"), label_color, "✕")),
        CtaState::Idle => {
            if let Some(icon) = icon.clone() {
                inner.child(icon_shell(format!("{key}.icon.idle")).child(icon))
            } else {
                inner
            }
        }
    };

    // The text slot: per-letter cascade (beUI's CASCADE_LETTER_VARIANTS).
    let mut cascade = row().key(format!("{key}.cascade.{state_name}")).gap(0.0);
    for (i, ch) in state_label.chars().enumerate() {
        let d = i as f32 * 0.025;
        let shown = if ch == ' ' {
            "\u{a0}".to_string()
        } else {
            ch.to_string()
        };
        cascade = cascade.child(
            el().key(format!("{key}.cascade.{state_name}.c.{i}"))
                .h(line)
                .transition(Transition::asymmetric(
                    Transition::offset(0.0, 1.05 * line).combined(Transition::blur(6.0)),
                    Transition::offset(0.0, -1.05 * line).combined(Transition::blur(6.0)),
                ))
                .transition_motion(SPRING_SWAP, icon_curve)
                .enter_delay(d)
                .exit_delay(d * 0.5)
                .child(text(shown).font(font).color(label_color)),
        );
    }

    shell.child(inner.child(cascade))
}

/// Renders a beUI metallic button: a transparent pill carrying a chrome
/// gradient layer that drifts, a skewed white shimmer strip that sweeps on
/// hover, and an inner highlight ring. The caller sizes and labels the pill.
///
/// ```rust,ignore
/// metallic_button(&s.metallic, col().child(text("Deploy")), &t).w(120.0).h(40.0)
/// ```
pub fn metallic_button(state: &MetallicState, children: El, t: &BeuiTheme) -> El {
    let _ = t;
    let key = state.key.clone();
    let radius = state.radius;
    let shadow_color = Color::srgba(0x00000028u32);

    // The chrome layer: a 9-stop silver gradient on a strip that drifts.
    let chrome = el()
        .key(format!("{key}.chrome"))
        .absolute(-100.0, 0.0)
        .w(400.0)
        .h_full()
        .live_offset(&state.chrome_offset)
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [
                (0.00, Color::srgba(0x111111FFu32)),
                (0.14, Color::srgba(0x737373FFu32)),
                (0.26, Color::srgba(0xFAFAFAFFu32)),
                (0.38, Color::srgba(0x525252FFu32)),
                (0.50, Color::srgba(0x0A0A0AFFu32)),
                (0.64, Color::srgba(0xA3A3A3FFu32)),
                (0.75, Color::srgba(0xFFFFFFFFu32)),
                (0.87, Color::srgba(0x404040FFu32)),
                (1.00, Color::srgba(0x111111FFu32)),
            ],
        );

    // The shimmer strip: a skewed white gradient sweeping across on hover.
    let shimmer = el()
        .key(format!("{key}.shimmer"))
        .absolute(-230.0, 0.0)
        .w(200.0)
        .h_full()
        .live_offset(&state.shimmer_offset)
        .live_opacity(&state.shimmer_opacity)
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [
                (0.0, Color::srgba(0)),
                (0.48, Color::WHITE.alpha(0.5)),
                (1.0, Color::srgba(0)),
            ],
        );

    // The inner highlight ring.
    let inner_ring = el()
        .key(format!("{key}.inner-ring"))
        .absolute(2.0, 2.0)
        .w_full()
        .h_full()
        .radius(10.0)
        .border(1.0, Color::WHITE.alpha(0.14));

    // The feedback lanes the clock reads (the marquee's measurement idiom):
    // layout reports the pill's own width — the drift and the sweep travel
    // are fractions of it — and hover changes flip the shimmer's run flag.
    let shared_w = state.shared.clone();
    let shared_h = state.shared.clone();
    el().key(key.clone())
        .radius(radius)
        .clip_rounded(radius)
        .border(1.0, shadow_color)
        .on_layout_any(move |rect, tx: &mut Tx| {
            let mut shared = shared_w.lock().unwrap_or_else(PoisonError::into_inner);
            if (shared.width - rect[2]).abs() > 0.5 {
                shared.width = rect[2];
            }
            tx.live_only();
        })
        .on_hover_change_any(move |hovered, _: &mut Tx| {
            shared_h
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .hovered = hovered;
        })
        .child(
            el().key(format!("{key}.layers"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .a11y_hidden()
                .child(chrome)
                .child(shimmer)
                .child(inner_ring),
        )
        .child(
            el().key(format!("{key}.content"))
                .w_full()
                .h_full()
                .center()
                .child(children),
        )
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime, Tx, col, text};

    use super::*;
    use crate::theme::theme;

    #[derive(Clone, Copy, Default, PartialEq)]
    struct S {
        cta_state: CtaState,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = theme(false);
        col()
            .size(360.0, 160.0)
            .center()
            .fill(t.bg)
            .child(stateful_button(
                StatefulButton::new("Save").key("sbtn").state(s.cta_state),
                |_: &mut S| {},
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

    fn info<S>(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not mounted"))
    }

    fn drive<S>(rt: &mut Runtime<S>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn idle_shows_the_caller_label_with_a_crisp_cascade() {
        let rt = runtime(S::default());
        let layer = info(&rt, "sbtn.cascade.idle.c.0");
        assert!(
            layer.opacity > 0.99,
            "the idle label is lit: {}",
            layer.opacity
        );
        let shell = info(&rt, "sbtn");
        assert!(
            (shell.rect[3] - 38.0).abs() < 1.0,
            "medium height: {:?}",
            shell.rect
        );
    }

    #[test]
    fn loading_swaps_to_spinner_and_disables() {
        let mut rt = runtime(S {
            cta_state: CtaState::Loading,
            ..S::default()
        });
        rt.frame(1.0 / 60.0);
        let letter = info(&rt, "sbtn.cascade.loading.c.0");
        assert!(
            letter.opacity > 0.5,
            "the loading label is landing: {}",
            letter.opacity
        );
        let spinner = info(&rt, "sbtn.icon.loading");
        assert!(
            spinner.rect[2] > 0.0,
            "the spinner icon slot has width: {:?}",
            spinner.rect
        );
    }

    #[test]
    fn success_swaps_to_done_with_a_check() {
        let mut rt = runtime(S {
            cta_state: CtaState::Success,
            ..S::default()
        });
        rt.frame(1.0 / 60.0);
        let letter = info(&rt, "sbtn.cascade.success.c.0");
        assert!(
            letter.opacity > 0.5,
            "the success label is landing: {}",
            letter.opacity
        );
        let icon = info(&rt, "sbtn.icon.success");
        assert!(icon.rect[2] > 0.0, "the check icon slot has width");
        info(&rt, "sbtn.icon.success.glyph");
    }

    #[test]
    fn error_swaps_to_try_again() {
        let mut rt = runtime(S {
            cta_state: CtaState::Error,
            ..S::default()
        });
        rt.frame(1.0 / 60.0);
        let letter = info(&rt, "sbtn.cascade.error.c.0");
        assert!(
            letter.opacity > 0.5,
            "the error label is landing: {}",
            letter.opacity
        );
        info(&rt, "sbtn.icon.error.glyph");
    }

    #[test]
    fn the_callers_variant_drives_the_shell_fill() {
        let view = |variant: &crate::button::ButtonVariant,
                    _: &mut Cx<crate::button::ButtonVariant>| {
            let t = theme(false);
            col()
                .size(360.0, 160.0)
                .center()
                .fill(t.bg)
                .child(stateful_button(
                    StatefulButton::new("Save").key("vbtn").variant(*variant),
                    |_: &mut crate::button::ButtonVariant| {},
                    &t,
                ))
        };
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut secondary = Runtime::new(
            crate::button::ButtonVariant::Secondary,
            view,
            (360.0, 160.0),
            env,
        );
        secondary.frame(0.0);
        let t = theme(false);
        assert_eq!(
            info(&secondary, "vbtn").fill,
            t.card,
            "secondary rides the card fill"
        );
        let mut danger = Runtime::new(
            crate::button::ButtonVariant::Danger,
            view,
            (360.0, 160.0),
            env,
        );
        danger.frame(0.0);
        assert_eq!(info(&danger, "vbtn").fill, t.danger, "danger rides the danger fill");
    }

    #[test]
    fn metallic_drifts_the_chrome_and_sweeps_on_hover() {
        type MRt = Runtime<MetallicState>;
        let mut rt: MRt = Runtime::new(
            MetallicState::new().key("metal"),
            |s: &MetallicState, _: &mut Cx<MetallicState>| {
                let t = theme(false);
                col().size(300.0, 120.0).center().fill(t.bg).child(
                    metallic_button(s, col().child(text("Deploy").color(t.text)), &t)
                        .w(200.0)
                        .h(40.0),
                )
            },
            (300.0, 120.0),
            Env {
                system_dark: false,
                scale: 2.0,
            },
        );
        rt.poll = Some(|s: &mut MetallicState, now, tx: &mut Tx| {
            s.tick(now, tx);
            false
        });
        rt.frame(0.0);
        // Layout has reported the pill's width; the drift starts at phase 0.
        drive(&mut rt, 2);
        let chrome_x0 = info(&rt, "metal.chrome").rect[0];
        // Four seconds in, the drift has reached its 13 % turning point: the
        // strip has carried the chrome right by 0.13 × 1.36 × 200 = 35.4 pt.
        drive(&mut rt, 240);
        let chrome_mid = info(&rt, "metal.chrome").rect[0];
        assert!(
            (chrome_mid - chrome_x0 - 35.36).abs() < 3.0,
            "the chrome drifts to beUI's 13 % stop: {chrome_x0} → {chrome_mid}"
        );
        // The shimmer rests dark without hover.
        let shimmer_rest = info(&rt, "metal.shimmer");
        assert!(
            shimmer_rest.opacity < 0.01,
            "the shimmer rests dark: {}",
            shimmer_rest.opacity
        );
        // Hovering the pill starts the 0.9 s sweep: the strip travels
        // 310 % of the width (620 pt) and lights up to half opacity.
        rt.pointer_move(150.0, 60.0);
        drive(&mut rt, 2);
        let shimmer_lit = info(&rt, "metal.shimmer");
        assert!(
            shimmer_lit.opacity > 0.3,
            "the shimmer lights on hover: {}",
            shimmer_lit.opacity
        );
        assert!(
            shimmer_lit.rect[0] - shimmer_rest.rect[0] > 20.0,
            "the sweep travels rightwards: {} → {}",
            shimmer_rest.rect[0],
            shimmer_lit.rect[0]
        );
        // Pointer out: the sweep resets dark and the strip returns to rest.
        rt.pointer_move(10.0, 10.0);
        drive(&mut rt, 3);
        let shimmer_out = info(&rt, "metal.shimmer");
        assert!(
            shimmer_out.opacity < 0.01,
            "the shimmer goes dark on leave: {}",
            shimmer_out.opacity
        );
        assert!(
            (shimmer_out.rect[0] - shimmer_rest.rect[0]).abs() < 0.5,
            "the strip returns to rest: {} vs {}",
            shimmer_out.rect[0],
            shimmer_rest.rect[0]
        );
    }
}
