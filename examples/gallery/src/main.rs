//! beUI gallery on Rune: the growing set of ported components.
//!
//! `cargo run -p gallery` opens the window;
//! `cargo run -p gallery -- --snap target/gallery.png` renders headlessly;
//! `-- --scene dark --snap target/gallery-dark.png` snapshots the dark theme.

#![forbid(unsafe_code)]

use beui::{Button, ButtonSize, ButtonVariant, Checkbox, Switch, button, checkbox, switch, theme};
use rune::tok::type_;
use rune::{AppSpec, Cx, El, col, row, text};

#[derive(Default)]
struct State {
    dark: bool,
    on: bool,
    done: bool,
    clicks: u32,
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = theme(s.dark);
    let title = text("beUI on Rune").font(type_::TITLE).color(t.text);
    let subtitle = text(if s.clicks == 0 {
        "First port: the button. Press one."
    } else {
        "Springs intact — the port is live."
    })
    .color(t.text_secondary);

    let actions = row()
        .gap(12.0)
        .child(button("Primary", Button::new(), |s: &mut State| s.clicks += 1, &t))
        .child(
            button(
                "Secondary",
                Button::new().variant(ButtonVariant::Secondary),
                |_: &mut State| {},
                &t,
            ),
        )
        .child(
            button(
                "Ghost",
                Button::new().variant(ButtonVariant::Ghost).size(ButtonSize::Small),
                |_: &mut State| {},
                &t,
            ),
        )
        .child(
            button(
                "Danger",
                Button::new().variant(ButtonVariant::Danger).size(ButtonSize::Large),
                |_: &mut State| {},
                &t,
            ),
        );

    let controls = row()
        .gap(20.0)
        .child(switch(
            Switch::new().checked(s.on),
            "Warp drive",
            |s: &mut State, v: bool| s.on = v,
            &t,
        ))
        .child(text(if s.on { "Warp drive: engaged" } else { "Warp drive: off" }).color(t.text_secondary))
        .child(checkbox(
            Checkbox::new().checked(s.done),
            "Ship it",
            |s: &mut State, v: bool| s.done = v,
            &t,
        ))
        .child(text(if s.done { "Task done" } else { "Task open" }).color(t.text_secondary));

    col()
        .w_full()
        .h_full()
        .center()
        .gap(16.0)
        .fill(t.bg)
        .child(title)
        .child(subtitle)
        .child(actions)
        .child(controls)
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[
            ("dark", |s: &mut State| s.dark = true),
            ("on", |s: &mut State| s.on = true),
            ("done", |s: &mut State| s.done = true),
        ],
        ..AppSpec::new("beUI Gallery", (560.0, 320.0), State::default, view)
    });
}
