//! The beUI `Input`, ported from React + Motion to a Rune element builder.
//!
//! A single-line field: beUI's boxed shell (card fill, hairline border, pill-adjacent
//! radius) around Rune's pooled `text_input`. The animated part is the focus
//! treatment — the shell lights an accent `:focus-within` ring the moment the
//! inner editor takes focus (click or keyboard), and it swaps to danger when
//! `invalid`, the way the React original animates its ring in.
//!
//! Text itself lives in a [`TextEdit`] in app state; the component never owns it.

use rune::tok::type_;
use rune::{El, Spring, TextEdit, Tx, el, text_input};

use crate::motion;
use crate::theme::BeuiTheme;

/// Knobs for [`input`]. Build it, tweak it, hand it in.
#[derive(Clone, Debug)]
pub struct Input {
    placeholder: String,
    label: Option<String>,
    invalid: bool,
    disabled: bool,
    width: Option<f32>,
    spring: Spring,
}

impl Default for Input {
    fn default() -> Self {
        Input {
            placeholder: String::new(),
            label: None,
            invalid: false,
            disabled: false,
            width: Some(280.0),
            spring: motion::QUICK,
        }
    }
}

impl Input {
    /// An idle, enabled field with beUI's quick shell spring.
    pub fn new() -> Input {
        Input::default()
    }

    /// Sets the empty-field hint text.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Input {
        self.placeholder = placeholder.into();
        self
    }

    /// Names the field for assistive technology (drawn placeholder stays separate).
    pub fn label(mut self, label: impl Into<String>) -> Input {
        self.label = Some(label.into());
        self
    }

    /// Swaps the border and focus ring to the danger ramp.
    pub fn invalid(mut self, invalid: bool) -> Input {
        self.invalid = invalid;
        self
    }

    /// Mutes the shell and takes the field out of focus order.
    pub fn disabled(mut self, disabled: bool) -> Input {
        self.disabled = disabled;
        self
    }

    /// Fixed shell width in points; `None` stretches it (`w_full`) inside the caller's layout.
    pub fn width(mut self, width: Option<f32>) -> Input {
        self.width = width;
        self
    }

    /// Overrides the shell spring (used when the caller animates the width).
    pub fn spring(mut self, spring: Spring) -> Input {
        self.spring = spring;
        self
    }
}

/// Renders a beUI input bound to a [`TextEdit`] in app state, mirroring the React
/// original's controlled-field shape: `edit` supplies the snapshot, `on_edit` routes
/// typing back, `on_submit` fires on Return in a paragraph.
///
/// ```rust,ignore
/// input(
///     Input::new().placeholder("you@example.com").invalid(s.touched && !s.email_ok),
///     &s.email,
///     |s: &mut App| &mut s.email,
///     |s: &mut App, _| s.touched = true,
///     &t,
/// )
/// ```
pub fn input<S: 'static>(
    cfg: Input,
    edit: &TextEdit,
    on_edit: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
    on_submit: impl Fn(&mut S, &mut Tx) + 'static,
    t: &BeuiTheme,
) -> El {
    let border = if cfg.invalid { t.danger } else { t.separator };
    let ring = if cfg.invalid { t.danger } else { t.accent };
    let fill = if cfg.disabled {
        t.control_track
    } else {
        t.card
    };

    let field = text_input(edit, type_::BODY)
        .single_line()
        .w_full()
        .color(t.text)
        .caret(t.accent, t.accent)
        .on_edit(on_edit)
        .on_submit(on_submit);
    let field = if cfg.placeholder.is_empty() {
        field
    } else {
        field.placeholder(cfg.placeholder.clone(), t.text_secondary)
    };
    let field = match &cfg.label {
        Some(label) => field.label(label),
        None => field,
    };
    let field = if cfg.disabled {
        field.disabled(true)
    } else {
        field
    };

    let mut shell = el()
        .key("input")
        .radius(10.0)
        .px(12.0)
        .py(9.0)
        .fill(fill)
        .border(1.0, border)
        .motion(cfg.spring)
        .focus_within_ring(2.0, 2.0, ring)
        .child(field);
    shell = match cfg.width {
        Some(w) => shell.w(w),
        None => shell.w_full(),
    };
    if cfg.disabled {
        shell = shell.dim(0.5);
    }
    shell
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Ime, Key, KeyEvent, Mods, Runtime, col};

    use super::*;

    #[derive(Default)]
    struct S {
        draft: TextEdit,
        submits: u32,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let t = crate::theme::theme(false);
        col()
            .w_full()
            .h_full()
            .center()
            .gap(16.0)
            .fill(t.bg)
            .child(input(
                Input::new().placeholder("Email"),
                &s.draft,
                |s: &mut S| &mut s.draft,
                |s: &mut S, _| s.submits += 1,
                &t,
            ))
    }

    #[test]
    fn a_click_focuses_and_typing_lands_in_state() {
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), view, (320.0, 200.0), env);
        rt.frame(0.0);
        assert!(rt.state.draft.text.is_empty());

        let (x, y) = rt.find("input").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state.draft.focused,
            "clicking the shell focuses the editor"
        );

        rt.ime(Ime::Commit("beui".into()));
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.draft.text, "beui",
            "committed IME text lands in state"
        );
        assert_eq!(rt.state.submits, 0, "typing alone does not submit");

        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.submits, 1, "Return fires on_submit once");
    }

    #[test]
    fn disabled_fields_refuse_focus_and_typing() {
        fn disabled_view(s: &S, _: &mut Cx<S>) -> El {
            let t = crate::theme::theme(false);
            col().w_full().h_full().center().fill(t.bg).child(input(
                Input::new().disabled(true),
                &s.draft,
                |s: &mut S| &mut s.draft,
                |_: &mut S, _| {},
                &t,
            ))
        }
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(S::default(), disabled_view, (320.0, 200.0), env);
        rt.frame(0.0);

        let (x, y) = rt.find("input").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.draft.focused, "a disabled field takes no focus");

        rt.ime(Ime::Commit("nope".into()));
        rt.frame(1.0 / 60.0);
        assert!(rt.state.draft.text.is_empty(), "and swallows typing");
    }
}
