//! beUI gallery on Rune: the growing set of ported components.
//!
//! `cargo run -p gallery` opens the window;
//! `cargo run -p gallery -- --snap target/gallery.png` renders headlessly;
//! `-- --scene dark --snap target/gallery-dark.png` snapshots the dark theme.

#![forbid(unsafe_code)]

use beui::{
    Accordion, AccordionItem, Alert, AlertVariant, Avatar, AvatarGroup, Badge, BadgeVariant,
    Breadcrumb, Button, ButtonSize, ButtonVariant, Card, CardFooter, CardHeader, CardSize,
    CardVariant, Checkbox, Collapsible, Input, Loader, LoaderVariant, Pagination, RadioGroup,
    Switch, Tabs, accordion, alert, avatar_group, badge, breadcrumb, button, card, card_footer,
    card_header, checkbox, collapsible, input, loader, pagination, radio_group, switch, tabs, theme,
};
use rune::tok::type_;
use rune::{AppSpec, Cx, El, ScrollSpec, col, row, text};

struct State {
    dark: bool,
    on: bool,
    done: bool,
    pick: usize,
    errors: u32,
    clicks: u32,
    email: rune::TextEdit,
    invite: rune::TextEdit,
    locked: rune::TextEdit,
    touched: bool,
    hovered_avatar: Option<usize>,
    tab: usize,
    picked: bool,
    route: usize,
    page: usize,
    alert_open: bool,
    details_open: bool,
    open_row: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        State {
            dark: false,
            on: false,
            done: false,
            pick: 0,
            errors: 0,
            clicks: 0,
            email: rune::TextEdit::default(),
            invite: rune::TextEdit::default(),
            locked: rune::TextEdit::default(),
            touched: false,
            hovered_avatar: None,
            tab: 0,
            picked: false,
            route: 0,
            page: 0,
            // beUI's alert starts shown (defaultOpen).
            alert_open: true,
            details_open: false,
            open_row: None,
        }
    }
}

const DECK: [&str; 3] = ["Overview", "Details", "Activity"];
const PATH: [&str; 4] = ["Station", "Fleet", "Warp cores", "Specs"];

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = theme(s.dark);
    let title = text("beUI on Rune").font(type_::TITLE).color(t.text);
    let subtitle = text(if s.clicks == 0 {
        "Buttons, switch, checkbox, radio — press something."
    } else {
        "Springs intact — the port is live."
    })
    .color(t.text_secondary);

    let actions = row()
        .gap(12.0)
        .child(button(
            "Primary",
            Button::new(),
            |s: &mut State| s.clicks += 1,
            &t,
        ))
        .child(button(
            "Fail",
            Button::new().variant(ButtonVariant::Danger),
            |s: &mut State| s.errors += 1,
            &t,
        ))
        .child(button(
            "Secondary",
            Button::new().variant(ButtonVariant::Secondary),
            |_: &mut State| {},
            &t,
        ))
        .child(button(
            "Ghost",
            Button::new()
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Small),
            |_: &mut State| {},
            &t,
        ))
        .child(button(
            "Danger",
            Button::new()
                .variant(ButtonVariant::Danger)
                .size(ButtonSize::Large),
            |_: &mut State| {},
            &t,
        ));

    let controls = row()
        .gap(20.0)
        .center_y()
        .child(switch(
            Switch::new().checked(s.on),
            "Warp drive",
            |s: &mut State, v: bool| s.on = v,
            &t,
        ))
        .child(
            text(if s.on {
                "Warp drive: engaged"
            } else {
                "Warp drive: off"
            })
            .color(t.text_secondary),
        )
        .child(checkbox(
            Checkbox::new().checked(s.done),
            "Ship it",
            |s: &mut State, v: bool| s.done = v,
            &t,
        ))
        .child(text(if s.done { "Task done" } else { "Task open" }).color(t.text_secondary));

    let email_ok = s.email.text.contains('@');
    let fields = col()
        .gap(10.0)
        .child(
            col()
                .gap(6.0)
                .child(
                    text("Work email")
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                )
                .child(input(
                    Input::new()
                        .placeholder("you@station.dev")
                        .label("Work email")
                        .invalid(s.touched && !email_ok),
                    &s.email,
                    |s: &mut State| &mut s.email,
                    |s: &mut State, _| s.touched = true,
                    &t,
                )),
        )
        .child(input(
            Input::new()
                .placeholder("Invite code (locked)")
                .disabled(true)
                .width(None),
            &s.locked,
            |s: &mut State| &mut s.locked,
            |_: &mut State, _| {},
            &t,
        ));

    let prefs = row()
        .gap(24.0)
        .center_y()
        .child(radio_group(
            RadioGroup::new()
                .options(["Email", "SMS", "Push"])
                .selected(s.pick),
            |s: &mut State, i: usize| s.pick = i,
            &t,
        ))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(badge(
                    Badge::new("Beta").dot(true).variant(BadgeVariant::Neutral),
                    &t,
                ))
                .child(badge(Badge::new(format!("{} errors", s.errors)), &t)),
        );

    let crew = row()
        .gap(12.0)
        .center_y()
        .child(avatar_group(
            AvatarGroup::new([
                Avatar::new("AB"),
                Avatar::new("CD").hue(1),
                Avatar::new("EF").hue(2),
                Avatar::new("GH").hue(3),
                Avatar::new("IJ").hue(4),
                Avatar::new("KL").hue(5),
            ]),
            s.hovered_avatar,
            |s: &mut State, i: Option<usize>| s.hovered_avatar = i,
            &t,
        ))
        .child(
            text(if s.hovered_avatar.is_some() {
                "Hovering — popped over the stack"
            } else {
                "Hover a face — it pops over the stack"
            })
            .color(t.text_secondary),
        );

    let deck = row()
        .gap(12.0)
        .center_y()
        .child(tabs(
            Tabs::new(DECK).selected(s.tab),
            |s: &mut State, i: usize| s.tab = i,
            &t,
        ))
        .child(text(format!("Deck: {}", DECK[s.tab.min(DECK.len() - 1)])).color(t.text_secondary));

    let trails = row()
        .gap(16.0)
        .center_y()
        .child(breadcrumb(
            Breadcrumb::new(PATH).max_items(None),
            s.route,
            |s: &mut State, i: usize| s.route = i,
            &t,
        ))
        .child(
            text(format!("Route: {}", PATH[s.route.min(PATH.len() - 1)])).color(t.text_secondary),
        );

    let pages = row()
        .gap(16.0)
        .center_y()
        .child(pagination(
            Pagination::new(["1", "2", "3", "4", "5"]),
            s.page,
            |s: &mut State, i: usize| s.page = i,
            &t,
        ))
        .child(text(format!("Page: {}", s.page.min(4) + 1)).color(t.text_secondary));

    // The alert swaps with its own "Show alert" button — drop the child and
    // the surface folds away; attach it again and it eases back in.
    let mut alerts = col().gap(12.0).w(420.0);
    if s.alert_open {
        alerts = alerts.child(alert(
            Alert::new("A little heads up")
                .variant(AlertVariant::Info)
                .description("Your changes are saved automatically as you work.")
                .action(button(
                    "Undo",
                    Button::new()
                        .size(ButtonSize::Small)
                        .variant(ButtonVariant::Secondary),
                    |_: &mut State| {},
                    &t,
                )),
            |s: &mut State| s.alert_open = false,
            &t,
        ));
    } else {
        alerts = alerts.child(button(
            "Show alert",
            Button::new()
                .size(ButtonSize::Small)
                .variant(ButtonVariant::Secondary),
            |s: &mut State| s.alert_open = true,
            &t,
        ));
    }

    // beUI's usage example: the details collapsible with a body control that
    // closes it from inside.
    let details = col()
        .w(420.0)
        .child(collapsible(
            Collapsible::new(
                "Additional information",
                col()
                    .w_full()
                    .pt(12.0)
                    .gap(12.0)
                    .child(
                        text("Keep extra information tucked away until you need it.")
                            .color(t.text_secondary)
                            .wrap(),
                    )
                    .child(button(
                        "Close details",
                        Button::new()
                            .size(ButtonSize::Small)
                            .variant(ButtonVariant::Ghost),
                        |s: &mut State| s.details_open = false,
                        &t,
                    )),
            )
            .open(s.details_open),
            |s: &mut State, open: bool| s.details_open = open,
            &t,
        ));

    let rows = accordion(
        Accordion::new([
            AccordionItem::new("brief", "Release Brief")
                .description("Collect launch notes, owners, and risks in one compact handoff."),
            AccordionItem::new("checklist", "Launch Checklist")
                .description("Verify copy, links, analytics, rollback steps, and final approvals."),
            AccordionItem::new("calendar", "Rollout Calendar")
                .description("Plan announcements, staging checks, and quiet periods on one timeline."),
        ]),
        s.open_row.as_deref(),
        |s: &mut State, v: Option<String>| s.open_row = v,
        &t,
    )
    .w(360.0);

    let loaders = row()
        .gap(16.0)
        .center_y()
        .child(loader(Loader::new(), &t))
        .child(loader(Loader::new().variant(LoaderVariant::Dots), &t))
        .child(loader(Loader::new().variant(LoaderVariant::Bars), &t))
        .child(loader(
            Loader::new().variant(LoaderVariant::DotMatrix).size(28.0),
            &t,
        ))
        .child(loader(Loader::new().variant(LoaderVariant::Comet), &t))
        .child(loader(Loader::new().variant(LoaderVariant::Helix), &t))
        .child(loader(Loader::new().variant(LoaderVariant::Newton), &t))
        .child(loader(
            Loader::new().variant(LoaderVariant::Dither).size(24.0),
            &t,
        ))
        .child(loader(Loader::new().color(t.accent).size(40.0), &t));

    let cards = row()
        .gap(16.0)
        .child(
            card(
                Card::new()
                    .variant(CardVariant::Muted)
                    .size(CardSize::Compact)
                    .width(260.0),
                &t,
            )
            .child(card_header(
                CardHeader::new("Crew kit")
                    .description("Muted surface, compact scale.")
                    .size(CardSize::Compact),
                &t,
            ))
            .child(
                card_footer(CardFooter::new().size(CardSize::Compact))
                    .child(text("Static shell").color(t.text_secondary)),
            ),
        )
        .child(
            card(
                Card::new()
                    .interactive(true)
                    .selected(s.picked)
                    .size(CardSize::Compact)
                    .width(260.0),
                &t,
            )
            .on_press(|s: &mut State| s.picked = !s.picked)
            .child(card_header(
                CardHeader::new("Team plan")
                    .description(if s.picked {
                        "Selected — the accent ring is on."
                    } else {
                        "Tap the card to select it."
                    })
                    .action(badge(
                        Badge::new("Beta").dot(true).variant(BadgeVariant::Neutral),
                        &t,
                    ))
                    .size(CardSize::Compact),
                &t,
            ))
            .child(
                card_footer(CardFooter::new().size(CardSize::Compact)).child(button(
                    if s.picked { "Unpick" } else { "Pick" },
                    Button::new().size(ButtonSize::Small),
                    |s: &mut State| s.picked = !s.picked,
                    &t,
                )),
            ),
        );

    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(
            col()
                .w_full()
                .h_full()
                .scroll(ScrollSpec::default())
                .items_center()
                .pt(20.0)
                .pb(24.0)
                .gap(16.0)
                .child(title)
                .child(subtitle)
                .child(actions)
                .child(controls)
                .child(row().gap(24.0).center_y().child(fields).child(input(
                    Input::new().placeholder("Invite code").width(Some(220.0)),
                    &s.invite,
                    |s: &mut State| &mut s.invite,
                    |_: &mut State, _| {},
                    &t,
                )))
                .child(prefs)
                .child(crew)
                .child(deck)
                .child(trails)
                .child(pages)
                .child(alerts)
                .child(details)
                .child(rows)
                .child(loaders)
                .child(cards),
        )
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[
            ("dark", |s: &mut State| s.dark = true),
            ("on", |s: &mut State| s.on = true),
            ("done", |s: &mut State| s.done = true),
            ("radio", |s: &mut State| s.pick = 2),
            ("invalid", |s: &mut State| {
                s.touched = true;
                s.email.text = "not-an-email".into();
            }),
            ("typed", |s: &mut State| {
                s.email.text = "warp@station.dev".into();
                s.invite.text = "BEUI-2026".into();
            }),
            ("crew-hover", |s: &mut State| s.hovered_avatar = Some(2)),
            ("tab", |s: &mut State| s.tab = 2),
            ("picked", |s: &mut State| s.picked = true),
            ("route", |s: &mut State| s.route = 2),
            ("page", |s: &mut State| s.page = 3),
            ("alert", |s: &mut State| s.alert_open = true),
            ("details", |s: &mut State| s.details_open = true),
            ("acc", |s: &mut State| s.open_row = Some("checklist".into())),
        ],
        ..AppSpec::new("beUI Gallery", (640.0, 920.0), State::default, view)
    });
}
