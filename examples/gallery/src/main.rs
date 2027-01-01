//! beUI gallery on Rune: the growing set of ported components.
//!
//! `cargo run -p gallery` opens the window;
//! `cargo run -p gallery -- --snap target/gallery.png` renders headlessly;
//! `-- --scene dark --snap target/gallery-dark.png` snapshots the dark theme.
//! Scenes pinning rows far down the page (the CTA states, the deploy swap,
//! the parked tilt card, the toast stack, the sortable board, the range
//! demo) read best with the window grown to fit the content:
//! `-- --scene cta-loading --size 640x3400 --snap target/cta-loading.png`.

#![forbid(unsafe_code)]

use beui::{
    Accordion, AccordionItem, ActionSwap, AdaptiveStepper, AdaptiveStepperState, Alert,
    AlertVariant, ArcPicker, ArcPickerOption, ArcPickerSide, ArcPickerState, AspectRatio, Avatar,
    AvatarGroup, Badge, BadgeVariant, BeuiTheme, Breadcrumb, Button, ButtonSize, ButtonVariant,
    Card, CardFooter, CardHeader, CardSize, CardVariant, CellAlign, Checkbox, Collapsible,
    CtaState, DigitSwap, ExpandableButton, ExpandableChip, Input, Loader, LoaderVariant,
    MarqueeState, MetallicState, MoveDirection, Pagination, Parallax, RadioGroup, RangeSlider,
    RangeSliderState, ScrollArea, ScrollProgress, ScrollReveal, ScrollRevealState, ScrollState,
    ScrollTarget, ScrollTo, SortDirection, SortState, SortableList, SortableMsg, SortableState,
    Split, SplitFlapBoard, StatefulButton, SwapAnimation, SwapItem, Switch, Table, TableColumn,
    Tabs, TextCascade, TextReveal, ThemeToggle, Ticker, TiltState, Timeline, TimelineEvent, Toast,
    ToastAction, ToastPress, ToastStack, ToastState, ToastStatus, Tooltip, TooltipShared,
    WaveRevealState, accordion, action_swap, adaptive_stepper, alert, arc_picker, aspect_ratio,
    avatar_group, badge, bell_icon, breadcrumb, button, card, card_footer, card_header, checkbox,
    collapsible, cross_icon, digit_swap, expandable_button, expandable_chip, input, loader,
    marquee, metallic_button, pagination, parallax, radio_group, range_slider, scroll_area,
    scroll_progress_bar, scroll_reveal, scroll_to, sortable_list, split_flap, stateful_button,
    switch, table, tabs, text_cascade, text_reveal, theme, theme_toggle, ticker, tilt_card,
    timeline, toast_stack, tooltip, wave_reveal,
};
use rune::tok::type_;
use rune::{
    AppSpec, Color, Cx, El, GridTrack, Pixels, ScrollSpec, Side, TextStyle, Tx, col, el, row,
    spacer, text,
};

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
    ratio_pick: usize,
    photo: Pixels,
    tl_scroll: f32,
    tl_pick: usize,
    num: i64,
    code: usize,
    reveal: u32,
    phrase: usize,
    reduced_motion: bool,
    table_rows: Vec<Vec<String>>,
    table_sort: Option<SortState>,
    table_selected: Vec<String>,
    table_loading: bool,
    /// beUI's split-flap demo: a departures board — twelve flap columns (four
    /// rows of time / destination / status) cycling the demo's snapshots.
    departures: Vec<SplitFlapBoard>,
    dep_board: usize,
    dep_last: f64,
    /// beUI's marquee demo: the partner-logo strip looping below the board.
    strip: MarqueeState,
    /// beUI's wave-reveal usage example: the invite card's two screens.
    wave: WaveRevealState,
    revealed: bool,
    /// beUI's action-swap usage example: the deploy button stepping through
    /// its three states.
    deploy: usize,
    deploy_animation: SwapAnimation,
    /// beUI's CTA demo: the stateful button walking idle → loading → success
    /// on a poll-owned beat, and the metallic button's drift/shimmer clock.
    cta_state: CtaState,
    cta_armed: bool,
    cta_since: Option<f64>,
    metallic: MetallicState,
    /// beUI's tilt-card usage example: the Premium card leaning toward a
    /// virtual pointer (the snapshot scene parks a pose so the tilt reads
    /// in a still).
    tilt: TiltState,
    /// beUI's toast demo: the store behind the stack, plus the armed
    /// deploy beat that settles its loading toast into success (the CTA
    /// demo's poll-owned beat).
    toasts: ToastState,
    toast_load: Option<String>,
    toast_since: Option<f64>,
    /// beUI's sortable-list usage example: the studio priorities board — the
    /// caller-owned order store; the row copy lives in the demo table.
    tasks: SortableState,
    /// beUI's range-slider usage example: the drag-the-handle row — the
    /// caller owns the value, the lanes live in the store.
    range: f32,
    slider: RangeSliderState,
    /// beUI's arc-picker usage example: the time-of-day wheel — the caller
    /// owns the value and the curve side; the lanes live in the store.
    arc: ArcPickerState,
    arc_value: String,
    arc_side: ArcPickerSide,
    /// beUI's scroll-animation usage example: the smooth-scroll box and the
    /// kit around it — the store feeds the bar, the parallax pill and the
    /// two reveals (the head card sits in view, the tail one below the fold).
    scroll: ScrollState,
    reveal_head: ScrollRevealState,
    reveal_tail: ScrollRevealState,
    /// beUI's adaptive-stepper usage example: the guests wheel — the caller
    /// owns the value, the lanes live in the store.
    stepper: AdaptiveStepperState,
    stepper_value: f32,
    /// beUI's expandable-control usage example: the notifications pill and
    /// the React chip — the caller owns both expanded flags.
    notif_open: bool,
    chip_open: bool,
    /// beUI's tooltip usage example: the placements compass — one shared
    /// store for the row (one label at a time, the next opening instantly
    /// while the window is warm); the snapshot scene pins the top label open.
    tips: TooltipShared,
    tip_pinned: bool,
}

/// beUI's scroll-animation demo knobs: the smooth-scroll preview's box
/// (`h-64`) over 384 pt of width, 44 pt sections, and the kit's two reveal
/// cards and parallax stage between them.
const SCROLL_BOX_W: f32 = 384.0;
const SCROLL_BOX_H: f32 = 256.0;
const SCROLL_SECTION_H: f32 = 44.0;
const SCROLL_STAGE_H: f32 = 60.0;
const SCROLL_REVEAL_H: f32 = 72.0;
/// The demo content's total (15 sections, the stage, two reveals) and the
/// range the box can scroll — the snapshot beat's park target.
const SCROLL_CONTENT_H: f32 = 15.0 * SCROLL_SECTION_H + SCROLL_STAGE_H + 2.0 * SCROLL_REVEAL_H;
const SCROLL_MAX: f32 = SCROLL_CONTENT_H - SCROLL_BOX_H;

impl Default for State {
    fn default() -> Self {
        let mut state = State {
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
            ratio_pick: 0,
            photo: lakeside(),
            tl_scroll: 0.0,
            tl_pick: 0,
            num: 1234,
            code: 0,
            reveal: 0,
            phrase: 0,
            reduced_motion: false,
            table_rows: shipments(48),
            table_sort: None,
            table_selected: vec!["S-04".into()],
            table_loading: false,
            departures: (0..4)
                .flat_map(|r| {
                    (0..3).map(move |c| {
                        SplitFlapBoard::new("")
                            .key(format!("dep-{r}-{c}"))
                            .length(DEP_COLS[c])
                            .delay(r as f32 * 0.12)
                    })
                })
                .collect(),
            dep_board: 0,
            dep_last: 0.0,
            strip: MarqueeState::new().key("strip").speed(25.0),
            wave: WaveRevealState::new().key("invite").source([0.5, 0.82]),
            revealed: false,
            deploy: 0,
            deploy_animation: SwapAnimation::Roll,
            cta_state: CtaState::Idle,
            cta_armed: false,
            cta_since: None,
            metallic: MetallicState::new().key("chrome"),
            tilt: TiltState::new("tilt"),
            toasts: ToastState::new(),
            toast_load: None,
            toast_since: None,
            tasks: SortableState::new(TASKS.iter().map(|(id, _, _, _)| id.to_string()).collect()),
            range: 40.0,
            slider: RangeSliderState::new(),
            arc: ArcPickerState::new(),
            arc_value: "golden-hour".to_string(),
            arc_side: ArcPickerSide::Right,
            scroll: ScrollState::new(),
            reveal_head: ScrollRevealState::new(),
            reveal_tail: ScrollRevealState::new(),
            stepper: AdaptiveStepperState::new(),
            stepper_value: 2.0,
            notif_open: false,
            chip_open: false,
            tips: TooltipShared::new(),
            tip_pinned: false,
        };
        // beUI's demo mounts the tiles blank (initialValue "") so the first
        // snapshot flips in; the poll's first tick stamps it.
        set_departures(&mut state);
        // beUI's getItemLabel: the tasks' titles feed the announcements and
        // the handles' labels.
        state.tasks.set_labels(
            TASKS
                .iter()
                .map(|(id, title, _, _)| (id.to_string(), title.to_string())),
        );
        state
    }
}

const DECK: [&str; 3] = ["Overview", "Details", "Activity"];
const PATH: [&str; 4] = ["Station", "Fleet", "Warp cores", "Specs"];
/// beUI's usage example: ratio tabs over the framed picture.
const RATIO_LABELS: [&str; 3] = ["16:9", "1:1", "9:16"];
const RATIOS: [f32; 3] = [16.0 / 9.0, 1.0, 9.0 / 16.0];
/// beUI's DigitSwap example shape: a code whose trailing digits change.
const CODES: [&str; 3] = ["GATE 07", "BERTH 14", "DOCK 3B"];

/// beUI's sortable-list usage example: the four studio tasks with the
/// preview's amber / rose / blue / emerald icon tints (0xRRGGBB).
const TASKS: [(&str, &str, &str, u32); 4] = [
    (
        "research",
        "Collect references",
        "Find the right direction",
        0xf59e0b,
    ),
    (
        "design",
        "Explore the visual system",
        "Type, color, and composition",
        0xf43f5e,
    ),
    (
        "build",
        "Build the first prototype",
        "Make the interaction tangible",
        0x3b82f6,
    ),
    (
        "ship",
        "Ship something useful",
        "Polish the details and release",
        0x10b981,
    ),
];

/// beUI's arc-picker usage example: the twenty-two times of day the preview
/// wheels through.
const ARC_TIMES: [(&str, &str); 22] = [
    ("first-light", "First light"),
    ("dawn", "Dawn"),
    ("daybreak", "Daybreak"),
    ("sunrise", "Sunrise"),
    ("early-morning", "Early morning"),
    ("morning", "Morning"),
    ("late-morning", "Late morning"),
    ("midday", "Midday"),
    ("noon", "Noon"),
    ("afternoon", "Afternoon"),
    ("golden-hour", "Golden hour"),
    ("sunset", "Sunset"),
    ("blue-hour", "Blue hour"),
    ("dusk", "Dusk"),
    ("twilight", "Twilight"),
    ("evening", "Evening"),
    ("nightfall", "Nightfall"),
    ("night", "Night"),
    ("late-night", "Late night"),
    ("midnight", "Midnight"),
    ("deep-night", "Deep night"),
    ("starlight", "Starlight"),
];

/// The sortable demo's copy styles: the eyebrow (`text-[11px] uppercase
/// tracking-[0.18em]`), the title (`text-lg font-medium tracking-tight`) and
/// the tabular count (`text-xs tabular-nums`).
const EYEBROW_FONT: TextStyle = TextStyle {
    size: 11.0,
    weight: 500.0,
    line_height: 16.0,
    tracking: 2.0,
    ..type_::BODY
};
const TASK_TITLE_FONT: TextStyle = TextStyle {
    size: 18.0,
    weight: 500.0,
    line_height: 28.0,
    tracking: -0.25,
    ..type_::BODY
};
const COUNT_FONT: TextStyle = TextStyle {
    size: 12.0,
    weight: 400.0,
    line_height: 16.0,
    tracking: 0.0,
    ..type_::BODY
};
const ROW_TITLE_FONT: TextStyle = TextStyle {
    size: 14.0,
    weight: 500.0,
    line_height: 20.0,
    tracking: 0.0,
    ..type_::BODY
};
const ROW_DETAIL_FONT: TextStyle = TextStyle {
    size: 12.0,
    weight: 400.0,
    line_height: 16.0,
    tracking: 0.0,
    ..type_::BODY
};

/// beUI's split-flap demo: a departures board cycling three snapshots of the
/// same four flights, its columns five tiles of time and eight of the rest.
const DEP_COLS: [usize; 3] = [5, 8, 8];
const DEP_SNAPSHOTS: [[[&str; 3]; 4]; 3] = [
    [
        ["08:15", "LISBON", "BOARDING"],
        ["08:40", "OSLO", "ON TIME"],
        ["09:05", "KYOTO", "DELAYED"],
        ["09:30", "DENVER", "ON TIME"],
    ],
    [
        ["08:40", "OSLO", "BOARDING"],
        ["09:05", "KYOTO", "DELAYED"],
        ["09:30", "DENVER", "ON TIME"],
        ["09:55", "NAIROBI", "ON TIME"],
    ],
    [
        ["09:05", "KYOTO", "GATE 12"],
        ["09:30", "DENVER", "BOARDING"],
        ["09:55", "NAIROBI", "ON TIME"],
        ["10:20", "SANTIAGO", "CANCELED"],
    ],
];
/// beUI's demo interval: the board flips to the next snapshot every 4.5 s.
const DEP_CYCLE_SECS: f64 = 4.5;

/// beUI's marquee demo: the partner logos the strip loops through.
const LOGOS: [&str; 8] = [
    "Vercel", "Linear", "Stripe", "Figma", "GitHub", "Notion", "Loom", "Raycast",
];

/// Syncs Rune's reduced-motion gate and the clock-driven component knobs from
/// one flag, so the whole gallery can be snapped or run calmly.
fn set_reduced_motion(s: &mut State, yes: bool) {
    s.reduced_motion = yes;
    s.strip.set_reduce_motion(yes);
    for board in &mut s.departures {
        board.set_reduce_motion(yes);
    }
}

/// Points the twelve flap columns at the cycling snapshot's texts.
fn set_departures(s: &mut State) {
    for (r, row) in DEP_SNAPSHOTS[s.dep_board].iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            s.departures[r * 3 + c].set(*value);
        }
    }
}

/// The gallery's poll: drives the departure board's drum clocks, cycles its
/// snapshots every 4.5 s (beUI's demo's own setInterval), feeds the
/// marquee's loop clock and the toast store's countdowns. Returns whether
/// anything moved so the runtime only re-renders while something runs — the
/// marquee rides live publications and never asks for a rebuild.
fn flap_poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut moved = false;
    s.strip.tick(now, tx);
    s.wave.tick(now, tx);
    s.metallic.tick(now, tx);
    // beUI's toast demo: the store's clock — countdowns hold while the
    // stack is read, expiry retires the toast so its exit plays.
    moved |= s.toasts.tick(now);
    // beUI's demo beat: Save spends a beat loading, then lands on Saved.
    // Only an armed press runs the clock; the snapshot scenes hold a state.
    if s.cta_state == CtaState::Loading {
        let since = *s.cta_since.insert(now);
        if s.cta_armed && now - since >= 1.4 {
            s.cta_state = CtaState::Success;
            s.cta_armed = false;
            s.cta_since = None;
            moved = true;
        }
    } else {
        s.cta_since = None;
    }
    // beUI's toast.promise beat: the deploy toast spins until the beat
    // settles it — the status swap plays in place, a fresh countdown
    // carries it out. Only an armed press runs the clock; the snapshot
    // scenes hold a state.
    if let Some(id) = s.toast_load.clone() {
        let since = *s.toast_since.insert(now);
        if now - since >= 1.4 {
            s.toasts.set_status(&id, ToastStatus::Success);
            s.toasts.set_title(&id, "Warp core online");
            s.toast_load = None;
            s.toast_since = None;
            moved = true;
        }
    }
    // beUI's onAutoClose edge: the gallery has nothing to do when a
    // toast's time runs out, but the queue drains so it stays bounded.
    s.toasts.take_expired();
    if now - s.dep_last >= DEP_CYCLE_SECS {
        s.dep_last = now;
        s.dep_board = (s.dep_board + 1) % DEP_SNAPSHOTS.len();
        set_departures(s);
        moved = true;
    }
    for board in &mut s.departures {
        moved |= board.tick(now, tx);
    }
    moved
}

/// One of the scroll demo's section rows (beUI's `bg-muted/60 rounded-2xl`
/// sections).
fn scroll_section(i: usize, t: &BeuiTheme) -> El {
    el().key(format!("scroll-sec-{i}"))
        .w_full()
        .h(SCROLL_SECTION_H)
        .radius(16.0)
        .center()
        .fill(t.control_track)
        .child(
            text(format!("Section {}", i + 1))
                .font(type_::BODY)
                .color(t.text_secondary),
        )
}

/// One of the scroll demo's reveal cards (the reveal demo's tinted slides).
fn scroll_reveal_card(key: &str, label: &str, t: &BeuiTheme) -> El {
    el().key(key)
        .w_full()
        .h(SCROLL_REVEAL_H)
        .radius(16.0)
        .center()
        .fill(t.accent.alpha(0.15))
        .child(text(label).font(type_::BODY).color(t.accent))
}

/// beUI's example picture — "A lakeside cabin beneath mountains, reflected in
/// the water" — painted procedurally so the gallery ships no assets: a dusk
/// sky over two ridgelines, a lit cabin at the shore, and the whole scene
/// mirrored in the lake with ripple bands. Its 1000 × 667 intrinsic size
/// mirrors the upstream source image, so every frame ratio crops it
/// differently (16:9 trims the sky, 9:16 trims the shores).
fn lakeside() -> Pixels {
    const W: u32 = 1000;
    const H: u32 = 667;
    /// Waterline, as a fraction of the height.
    const HORIZON: f32 = 0.54;

    let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };

    // Above the waterline, as a function of (u, v): dusk sky, two ridgelines
    // and the cabin. The lake mirrors this whole column, cabin included.
    let scene = |u: f32, v: f32| -> [f32; 3] {
        let mut c = mix(
            [72.0, 96.0, 148.0],   // dusk blue up top
            [224.0, 210.0, 196.0], // pale warm haze at the horizon
            (v / HORIZON).clamp(0.0, 1.0).powf(1.35),
        );
        let far = HORIZON - 0.13 - 0.055 * (u * 6.5 + 1.2).sin() - 0.025 * (u * 15.0).sin();
        if v > far {
            c = mix(
                c,
                [118.0, 130.0, 158.0],
                ((v - far) * 220.0).clamp(0.0, 1.0),
            );
        }
        let near = HORIZON - 0.055 - 0.045 * (u * 9.0 + 4.0).sin() - 0.018 * (u * 21.0 + 2.0).sin();
        if v > near {
            c = mix(c, [64.0, 76.0, 104.0], ((v - near) * 260.0).clamp(0.0, 1.0));
        }
        // The cabin on the near shore, right of centre: timber walls, a
        // gabled roof with a chimney and two lit windows.
        let shore = HORIZON - 0.008;
        let (left, right) = (0.60, 0.735);
        let (peak, wall_top) = (0.395, 0.465);
        if v > wall_top && v <= shore && u > left && u < right {
            c = [52.0, 38.0, 32.0];
        }
        let mid = (left + right) / 2.0;
        if v > peak && v <= wall_top && u > left - 0.008 && u < right + 0.008 {
            let spread = (u - mid).abs() / ((right - left) / 2.0 + 0.008);
            if v - peak < (wall_top - peak) * (1.0 - spread) + 0.010 {
                c = [38.0, 28.0, 26.0];
            }
        }
        // Stone chimney on the near slope.
        if v > 0.355 && v <= peak && u > 0.618 && u < 0.638 {
            c = [46.0, 42.0, 44.0];
        }
        for (wx, wy) in [(0.622, 0.487), (0.706, 0.487)] {
            if (u - wx).abs() < 0.016 && (v - wy).abs() < 0.017 {
                c = [255.0, 198.0, 112.0];
            }
        }
        // A warm door between the windows.
        if (u - 0.6665).abs() < 0.012 && v > 0.492 && v <= shore {
            c = [96.0, 62.0, 40.0];
        }
        c
    };

    let mut rgba = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
            let c = if v <= HORIZON {
                scene(u, v)
            } else {
                // The lake: mirror the scene about the waterline (the cabin
                // reflects upside down), smear the row sideways into ripples,
                // and sink it toward deep water with depth.
                let depth = ((v - HORIZON) / (1.0 - HORIZON)).clamp(0.0, 1.0);
                let wave = (u * 42.0 + depth * 9.0).sin() * 0.0035 * (0.3 + depth);
                let m = (2.0 * HORIZON - v - wave).clamp(0.0, HORIZON - 0.0001);
                let reflected = scene(u + 0.004 * (v * 30.0).sin(), m);
                let mut c = mix(reflected, [24.0, 36.0, 58.0], depth.powf(1.4) * 0.85);
                let glint = ((u * 60.0 + v * 160.0).sin() + 1.0) / 2.0;
                let glint = glint * glint * (1.0 - depth) * 0.22;
                c[0] += glint * 90.0;
                c[1] += glint * 95.0;
                c[2] += glint * 100.0;
                c
            };
            rgba.extend_from_slice(&[
                c[0].clamp(0.0, 255.0) as u8,
                c[1].clamp(0.0, 255.0) as u8,
                c[2].clamp(0.0, 255.0) as u8,
                255,
            ]);
        }
    }
    let p = Pixels::new();
    p.set(W, H, rgba);
    p
}

/// beUI's example heart (`lucide Heart` at `size-4`), rebuilt from two lobes
/// and a rotated square so it never depends on font glyphs.
fn heart(color: Color) -> El {
    let lobe = |x: f32| {
        el().key(format!("heart-lobe-{x}"))
            .absolute(x, 0.0)
            .size(7.0, 7.0)
            .radius(3.5)
            .fill(color)
    };
    el().key("heart")
        .size(16.0, 14.0)
        .a11y_hidden()
        .child(lobe(0.0))
        .child(lobe(9.0))
        .child(
            el().key("heart-tip")
                .absolute(4.5, 4.5)
                .size(7.0, 7.0)
                .fill(color)
                .rotate(std::f32::consts::FRAC_PI_4),
        )
}

/// beUI's example meta: a heart and a tabular count.
fn likes(count: &str, t: &BeuiTheme) -> El {
    row()
        .gap(6.0)
        .center_y()
        .child(heart(t.text_secondary))
        .child(text(count.to_string()).color(t.text_secondary))
}

/// The example's rising line chart, rebuilt as bars: one rounded column per
/// point, tallest at the end of the run.
fn chart(points: &[f32], t: &BeuiTheme) -> El {
    let max = points.iter().cloned().fold(0.0f32, f32::max);
    let mut bars = row()
        .key("chart")
        .w_full()
        .h_full()
        .items_end()
        .gap(3.0)
        .px(10.0)
        .pb(8.0);
    for (i, p) in points.iter().enumerate() {
        let h = 8.0 + (p / max) * 44.0;
        bars = bars.child(
            el().key(format!("chart-bar-{i}"))
                .grow(1.0)
                .h(h)
                .radius(2.0)
                .fill(t.text.alpha(0.35 + 0.45 * (p / max))),
        );
    }
    bars
}

/// The example's phone mock: a rounded handset with a speaker, a headline bar
/// and a couple of content rows.
fn phone(t: &BeuiTheme) -> El {
    el().key("phone")
        .w_full()
        .h_full()
        .fill(t.control_track)
        .center()
        .child(
            col()
                .key("phone-body")
                .w(96.0)
                .h_full()
                .pt(12.0)
                .gap(6.0)
                .radius(18.0)
                .clip_rounded(18.0)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .items_center()
                .child(
                    el().key("phone-speaker")
                        .w(24.0)
                        .h(4.0)
                        .radius(2.0)
                        .fill(t.text.alpha(0.15)),
                )
                .child(
                    el().key("phone-line")
                        .w(64.0)
                        .h(8.0)
                        .radius(4.0)
                        .fill(t.text.alpha(0.15)),
                )
                .child(
                    el().key("phone-hero").w_full().grow(1.0).px(8.0).child(
                        el().key("phone-hero-box")
                            .w_full()
                            .h_full()
                            .radius(10.0)
                            .fill(t.text.alpha(0.06)),
                    ),
                )
                .child(
                    el().key("phone-row")
                        .w(72.0)
                        .h(6.0)
                        .radius(3.0)
                        .fill(t.text.alpha(0.1)),
                )
                .child(
                    el().key("phone-row2")
                        .w(56.0)
                        .h(6.0)
                        .radius(3.0)
                        .fill(t.text.alpha(0.1)),
                )
                .child(spacer()),
        )
}

/// The example's sync mock: two little panels trading rows.
fn sync(t: &BeuiTheme) -> El {
    let panel = |key: &'static str, w: f32, h: f32, rows: &[f32]| {
        let mut p = col()
            .key(key)
            .w(w)
            .h(h)
            .gap(5.0)
            .radius(10.0)
            .fill(t.bg)
            .border(1.0, t.card_border)
            .padding(8.0);
        for (i, frac) in rows.iter().enumerate() {
            p = p.child(
                el().key(format!("{key}-row-{i}"))
                    .w_full()
                    .h(5.0)
                    .radius(2.5)
                    .fill(t.text.alpha(0.15 - i as f32 * 0.04))
                    .w_frac(*frac),
            );
        }
        p
    };
    el().key("sync")
        .w_full()
        .h_full()
        .fill(t.control_track)
        .center()
        .gap(10.0)
        .child(panel("sync-a", 120.0, 88.0, &[0.75, 1.0, 0.6]))
        .child(panel("sync-b", 52.0, 64.0, &[0.7, 1.0, 0.55]))
}

/// The example's grid mock: six tiles fading with distance.
fn grid(t: &BeuiTheme) -> El {
    let mut tiles = el()
        .key("grid")
        .w_full()
        .h_full()
        .fill(t.control_track)
        .padding(12.0)
        .grid_columns(&[GridTrack::fr(1.0); 3])
        .gap(8.0);
    for i in 0..6 {
        tiles = tiles.child(
            el().key(format!("grid-tile-{i}"))
                .radius(12.0)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .opacity(1.0 - i as f32 * 0.1),
        );
    }
    tiles
}

/// The example's keys mock: two key caps over a placeholder bar.
fn keys(t: &BeuiTheme) -> El {
    col()
        .key("keys")
        .w_full()
        .h_full()
        .fill(t.control_track)
        .items_center()
        .justify_center()
        .gap(10.0)
        .child(
            row()
                .gap(6.0)
                .child(
                    el().key("key-cmd")
                        .size(40.0, 40.0)
                        .radius(10.0)
                        .fill(t.bg)
                        .border(1.0, t.card_border)
                        .center()
                        .child(text("⌘").color(t.text)),
                )
                .child(
                    el().key("key-k")
                        .size(40.0, 40.0)
                        .radius(10.0)
                        .fill(t.bg)
                        .border(1.0, t.card_border)
                        .center()
                        .child(text("K").color(t.text)),
                ),
        )
        .child(
            el().key("keys-bar")
                .w(96.0)
                .h(6.0)
                .radius(3.0)
                .fill(t.text.alpha(0.1)),
        )
}

/// The example's release mock: the accent surface with the big version.
fn release(t: &BeuiTheme) -> El {
    el().key("release")
        .w_full()
        .h_full()
        .fill(t.accent)
        .center()
        .child(
            text("2.0")
                .font(TextStyle {
                    size: 40.0,
                    weight: 500.0,
                    line_height: 44.0,
                    tracking: -1.6,
                    ..type_::BODY
                })
                .color(t.on_accent),
        )
}

/// beUI's example events: the Lumen release history.
fn timeline_events(t: &BeuiTheme) -> Vec<TimelineEvent> {
    vec![
        TimelineEvent::new("beta", "2025-06-12", "Private beta opens")
            .media(grid(t))
            .meta(likes("1,204", t)),
        TimelineEvent::new("android", "2025-08-03", "Lumen for Android")
            .media(phone(t))
            .meta(likes("3,918", t)),
        TimelineEvent::new("offline", "2025-10-14", "Offline drafts")
            .media(sync(t))
            .meta(likes("4,827", t)),
        TimelineEvent::new("signups", "2025-11-20", "Weekly signups double")
            .media(chart(
                &[
                    4.0, 5.0, 4.0, 6.0, 5.0, 7.0, 6.0, 9.0, 8.0, 12.0, 11.0, 15.0,
                ],
                t,
            ))
            .meta(likes("6,175", t)),
        TimelineEvent::new("spaces", "2026-01-09", "Shared spaces")
            .media(grid(t))
            .meta(likes("2,640", t)),
        TimelineEvent::new("command", "2026-03-17", "The command menu")
            .media(keys(t))
            .meta(likes("5,302", t)),
        TimelineEvent::new("rank", "2026-05-28", "Top 10 in productivity")
            .media(chart(
                &[
                    3.0, 4.0, 6.0, 5.0, 8.0, 9.0, 8.0, 11.0, 13.0, 12.0, 14.0, 16.0,
                ],
                t,
            ))
            .meta(likes("13,916", t)),
        TimelineEvent::new("two", "2026-08-05", "Lumen 2.0")
            .media(release(t))
            .meta(likes("27,130", t)),
    ]
}

/// The table's columns (beUI's usage shape: sortable crate name, status,
/// right-aligned numeric qty).
fn table_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::new("crate", "Crate").sortable(true),
        TableColumn::new("status", "Status").width(120.0),
        TableColumn::new("qty", "Qty")
            .sortable(true)
            .align(CellAlign::Right)
            .width(72.0),
    ]
}

/// Deterministic shipment rows: 48 to start, another page appended each time
/// the table's end-reached callback fires, capped so the demo stays bounded.
fn shipments(count: usize) -> Vec<Vec<String>> {
    let statuses = ["In transit", "Delivered", "Packing", "Hold"];
    (0..count)
        .map(|i| {
            vec![
                format!("S-{:02}", i + 1),
                statuses[i % statuses.len()].to_string(),
                (1 + (i * 7) % 24).to_string(),
            ]
        })
        .collect()
}

/// beUI's preview row: the tinted icon disc (size-10 rounded-full), the
/// title/detail copy, the tabular index and the trailing border ring.
fn task_row(index: usize, id: &str, t: &BeuiTheme) -> El {
    let Some((_, title, detail, tint)) = TASKS.iter().find(|(key, _, _, _)| *key == id) else {
        return el().key(format!("task.{id}"));
    };
    let tint_raw = *tint;
    let tint = Color::srgba((tint_raw << 8) | 0xFF);
    let wash = Color::srgba((tint_raw << 8) | 0x1A);
    row()
        .key(format!("task.{id}"))
        .gap(12.0)
        .items_center()
        .child(
            el().key(format!("task.disc.{id}"))
                .size(40.0, 40.0)
                .radius(20.0)
                .fill(wash)
                .center()
                .child(task_glyph(id, tint)),
        )
        .child(
            col()
                .key(format!("task.copy.{id}"))
                .gap(2.0)
                .grow(1.0)
                .shrink_by(0.0)
                .min_w(0.0)
                .child(
                    text(*title)
                        .key(format!("task.title.{id}"))
                        .font(ROW_TITLE_FONT)
                        .color(t.text),
                )
                .child(
                    text(*detail)
                        .key(format!("task.detail.{id}"))
                        .font(ROW_DETAIL_FONT)
                        .color(t.text_secondary),
                ),
        )
        .child(
            text(format!("{:02}", index + 1))
                .key(format!("task.idx.{id}"))
                .font(COUNT_FONT)
                .color(t.text_secondary),
        )
        .child(
            el().key(format!("task.ring.{id}"))
                .size(14.0, 14.0)
                .radius(7.0)
                .border(1.5, t.separator),
        )
}

/// The four preview icons, simplified bar-and-disc reads of the lucide set:
/// FileText's page with lines, Palette's disc with the thumb hole, Layers'
/// three sheets and Rocket's rising arrow.
fn task_glyph(id: &str, color: Color) -> El {
    let bar = |k: &str, x: f32, y: f32, w: f32, h: f32| {
        el().key(format!("task.glyph.{id}.{k}"))
            .absolute(x, y)
            .size(w, h)
            .radius(h / 2.0)
            .fill(color)
    };
    match id {
        "research" => el()
            .key(format!("task.glyph.{id}"))
            .size(14.0, 14.0)
            .child(
                el().key(format!("task.glyph.{id}.page"))
                    .absolute(2.0, 1.0)
                    .size(10.0, 12.0)
                    .radius(2.0)
                    .border(1.4, color),
            )
            .child(bar("l1", 4.4, 5.2, 5.2, 1.4))
            .child(bar("l2", 4.4, 7.6, 5.2, 1.4)),
        "design" => el()
            .key(format!("task.glyph.{id}"))
            .size(14.0, 14.0)
            .child(
                el().key(format!("task.glyph.{id}.pal"))
                    .absolute(1.5, 1.5)
                    .size(11.0, 11.0)
                    .radius(5.5)
                    .border(1.4, color),
            )
            .child(
                el().key(format!("task.glyph.{id}.hole"))
                    .absolute(5.8, 5.8)
                    .size(2.4, 2.4)
                    .radius(1.2)
                    .fill(color),
            ),
        "build" => el()
            .key(format!("task.glyph.{id}"))
            .size(14.0, 14.0)
            .child(bar("a", 3.0, 3.2, 8.0, 1.6))
            .child(bar("b", 3.0, 6.2, 8.0, 1.6))
            .child(bar("c", 3.0, 9.2, 8.0, 1.6)),
        _ => el()
            .key(format!("task.glyph.{id}"))
            .size(14.0, 14.0)
            .child(
                el().key(format!("task.glyph.{id}.arm-l"))
                    .absolute(3.2, 4.0)
                    .size(5.0, 1.6)
                    .radius(0.8)
                    .fill(color)
                    .rotate(-std::f32::consts::FRAC_PI_4),
            )
            .child(
                el().key(format!("task.glyph.{id}.arm-r"))
                    .absolute(5.8, 4.0)
                    .size(5.0, 1.6)
                    .radius(0.8)
                    .fill(color)
                    .rotate(std::f32::consts::FRAC_PI_4),
            )
            .child(bar("trail", 6.2, 9.6, 1.6, 3.0)),
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.reduced_motion(s.reduced_motion);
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
        .child(
            button("Primary", Button::new(), |s: &mut State| s.clicks += 1, &t)
                .key("action-primary"),
        )
        .child(
            button(
                "Fail",
                Button::new().variant(ButtonVariant::Danger),
                |s: &mut State| s.errors += 1,
                &t,
            )
            .key("action-fail"),
        )
        .child(
            button(
                "Secondary",
                Button::new().variant(ButtonVariant::Secondary),
                |_: &mut State| {},
                &t,
            )
            .key("action-secondary"),
        )
        .child(
            button(
                "Ghost",
                Button::new()
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Small),
                |_: &mut State| {},
                &t,
            )
            .key("action-ghost"),
        )
        .child(
            button(
                "Danger",
                Button::new()
                    .variant(ButtonVariant::Danger)
                    .size(ButtonSize::Large),
                |_: &mut State| {},
                &t,
            )
            .key("action-danger"),
        );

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
        .child(text(if s.done { "Task done" } else { "Task open" }).color(t.text_secondary))
        // beUI's theme toggle: the press flips `s.dark` and every colour in
        // the gallery springs to the new scheme on Rune's motion springs —
        // the whole-page repaint beUI plays through the View Transition API.
        .child(theme_toggle(
            ThemeToggle::new().dark(s.dark),
            |s: &mut State| {
                s.dark = !s.dark;
            },
            &t,
        ))
        // Rune's reduced-motion gate, mirrored into the clock-driven stores
        // so the gallery can be run or snapped calmly.
        .child(
            button(
                if s.reduced_motion {
                    "Motion restored"
                } else {
                    "Calmer motion"
                },
                Button::new()
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Small),
                |s: &mut State| set_reduced_motion(s, !s.reduced_motion),
                &t,
            )
            .key("motion-toggle"),
        );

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
                .label("Invite code (locked)")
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
                .child(
                    badge(
                        Badge::new("Beta").dot(true).variant(BadgeVariant::Neutral),
                        &t,
                    )
                    .key("badge-beta"),
                )
                .child(badge(Badge::new(format!("{} errors", s.errors)), &t).key("badge-errors")),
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
    let details = col().w(420.0).child(collapsible(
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
            AccordionItem::new("calendar", "Rollout Calendar").description(
                "Plan announcements, staging checks, and quiet periods on one timeline.",
            ),
        ]),
        s.open_row.as_deref(),
        |s: &mut State, v: Option<String>| s.open_row = v,
        &t,
    )
    .w(360.0);

    // beUI's usage example: ratio tabs over the framed picture. The second
    // bar on screen takes its own matched id and aria-label; the picture is
    // the painted lakeside scene, cover-cropped and never stretched.
    let media = col()
        .gap(12.0)
        .child(tabs(
            Tabs::new(RATIO_LABELS)
                .id("ratio")
                .label("Aspect ratio")
                .selected(s.ratio_pick),
            |s: &mut State, i: usize| s.ratio_pick = i,
            &t,
        ))
        .child(aspect_ratio(
            AspectRatio::new(RATIOS[s.ratio_pick.min(RATIOS.len() - 1)])
                .width(400.0)
                .radius(16.0)
                .image(
                    &s.photo,
                    "A lakeside cabin beneath mountains, reflected in the water",
                ),
            &t,
        ));

    // beUI's preview: the Lumen release history on the drag stage. The stage
    // gets the gallery column's width; cards take 58% of it (the narrow-stage
    // branch) so the neighbours stay in view.
    let history = timeline(
        Timeline::new(timeline_events(&t))
            .stage_width(560.0)
            .height(400.0)
            .label("Lumen release history"),
        s.tl_scroll,
        |s: &mut State, v: f32| s.tl_scroll = v,
        |s: &mut State, i: usize| s.tl_pick = i,
        &t,
    );

    // beUI's data table: 48 virtualized shipment rows in a 320 pt viewport,
    // sortable by crate and qty, rows selectable with a select-all header
    // (mixed while the demo's one row is on), and another page of rows
    // arriving each time the scroll lands in the bottom four.
    let all_selected = s.table_selected.len() == s.table_rows.len();
    let some_selected = !s.table_selected.is_empty() && !all_selected;
    let grid = table(
        Table::new(table_columns())
            .height(320.0)
            .row_height(44.0)
            .selectable(true)
            .sort(s.table_sort.clone())
            .all_selected(all_selected)
            .some_selected(some_selected)
            .loading(s.table_loading)
            .label("Shipments"),
        s.table_rows.len(),
        |s: &State, i| s.table_rows[i][0].clone(),
        |s: &State, i| s.table_rows[i].clone(),
        |s: &State, i| s.table_selected.contains(&s.table_rows[i][0]),
        |s: &mut State, sort| {
            s.table_sort = sort;
            if let Some(sort) = &s.table_sort {
                let col = match sort.key.as_str() {
                    "qty" => 2usize,
                    _ => 0,
                };
                let numeric = col == 2;
                s.table_rows.sort_by(|a, b| {
                    let ord = if numeric {
                        a[col]
                            .parse::<u32>()
                            .unwrap_or(0)
                            .cmp(&b[col].parse::<u32>().unwrap_or(0))
                    } else {
                        a[col].cmp(&b[col])
                    };
                    if sort.direction == SortDirection::Asc {
                        ord
                    } else {
                        ord.reverse()
                    }
                });
            }
        },
        |s: &mut State, id: &str| {
            if let Some(p) = s.table_selected.iter().position(|x| x == id) {
                s.table_selected.remove(p);
            } else {
                s.table_selected.push(id.to_string());
            }
        },
        |s: &mut State, all: bool| {
            s.table_selected.clear();
            if all {
                for r in &s.table_rows {
                    s.table_selected.push(r[0].clone());
                }
            }
        },
        |s: &mut State| {
            if s.table_rows.len() < 200 {
                let next = shipments(s.table_rows.len() + 24);
                let add: Vec<Vec<String>> = next[s.table_rows.len()..].to_vec();
                s.table_rows.extend(add);
            }
        },
        &t,
    );

    // beUI's number animation: the rolling ticker counts the demo's warp
    // cores in slot-machine columns — a change rolls the ones place through
    // every face it passes and grows the number to the left on "999" →
    // "1,000" — while the fixed-slot swap slides the docking code's changed
    // glyphs through their slots, the trailing two riding the accent.
    let num_font = TextStyle {
        size: 28.0,
        weight: 500.0,
        line_height: 34.0,
        tracking: -0.5,
        ..type_::BODY
    };
    let numbers = col()
        .gap(12.0)
        .w(420.0)
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(
                    button(
                        "-",
                        Button::new()
                            .size(ButtonSize::Small)
                            .variant(ButtonVariant::Secondary),
                        |s: &mut State| s.num = (s.num - 1).max(0),
                        &t,
                    )
                    .key("num-dec"),
                )
                .child(ticker(
                    Ticker::new(s.num as f64)
                        .key("count")
                        .prefix("#")
                        .grouped(true)
                        .font(num_font),
                    &t,
                ))
                .child(
                    button(
                        "+",
                        Button::new()
                            .size(ButtonSize::Small)
                            .variant(ButtonVariant::Secondary),
                        |s: &mut State| s.num += 1,
                        &t,
                    )
                    .key("num-inc"),
                ),
        )
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(digit_swap(
                    DigitSwap::new(CODES[s.code.min(CODES.len() - 1)])
                        .key("code")
                        .suffix_length(2)
                        .suffix_color(t.accent)
                        .font(type_::TITLE),
                    &t,
                ))
                .child(
                    button(
                        "Next code",
                        Button::new()
                            .size(ButtonSize::Small)
                            .variant(ButtonVariant::Ghost),
                        |s: &mut State| s.code = (s.code + 1) % CODES.len(),
                        &t,
                    )
                    .key("code-next"),
                ),
        );

    // beUI's text reveal: the headline rises word by word on the heavier
    // reveal spring while each word unblurs, the subline drifts in behind a
    // 0.9 s lead delay with a lighter 6 px blur (Rune's Gaussian lane clamps
    // it to 4) and a 20 % rise, and the char line animates one letter at a
    // time inside its word groups. Rune lands the first paint settled, so the
    // Replay button re-keys the three reveals — beUI's demo's own replay —
    // and the cascade rolls its phrase letters left to right on Next phrase.
    let phrases: [&str; 3] = ["Install skills", "Open settings", "Ship updates"];
    let reveal_font = TextStyle {
        size: 32.0,
        weight: 600.0,
        line_height: 38.0,
        tracking: -1.0,
        ..type_::BODY
    };
    let replay = s.reveal.to_string();
    let reveal = col()
        .gap(10.0)
        .w(420.0)
        .child(text_reveal(
            TextReveal::new("Motion that feels")
                .line("considered.")
                .key("head")
                .font(reveal_font)
                .animation_key(replay.clone()),
            &t,
        ))
        .child(text_reveal(
            TextReveal::new("Word by word, with a soft blur.")
                .key("sub")
                .delay(0.9)
                .stagger(0.05)
                .blur(6.0)
                .y_offset(beui::YTravel::Fraction(0.2))
                .animation_key(replay.clone()),
            &t,
        ))
        .child(text_reveal(
            TextReveal::new("Letter by letter.")
                .key("chars")
                .split(Split::Char)
                .animation_key(replay),
            &t,
        ))
        .child(text_cascade(
            TextCascade::new(phrases[s.phrase.min(phrases.len() - 1)]).key("phrase"),
            &t,
        ))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    button(
                        "Replay reveal",
                        Button::new()
                            .size(ButtonSize::Small)
                            .variant(ButtonVariant::Ghost),
                        |s: &mut State| s.reveal += 1,
                        &t,
                    )
                    .key("reveal-replay"),
                )
                .child(
                    button(
                        "Next phrase",
                        Button::new()
                            .size(ButtonSize::Small)
                            .variant(ButtonVariant::Ghost),
                        move |s: &mut State| s.phrase = (s.phrase + 1) % phrases.len(),
                        &t,
                    )
                    .key("phrase-next"),
                ),
        );

    // beUI's split-flap demo: a departures board — three flap columns per
    // row (time, destination, status) whose tiles flipped in blank on mount
    // and cycle the demo's snapshots every 4.5 s (the poll's own interval),
    // each row a 0.12 s beat behind the one above it. The column labels sit
    // over the fixed tile counts so the rows line up.
    let dep_tile = 13.0_f32;
    let dep_gap = 0.1 * dep_tile;
    let col_w = |tiles: usize| tiles as f32 * dep_tile + (tiles - 1) as f32 * dep_gap;
    let dep_head = |label: &str, tiles: usize| {
        el().w(col_w(tiles))
            .child(text(label).font(type_::LABEL).color(t.text_secondary))
    };
    let dep_row = |s: &State, t: &BeuiTheme, r: usize| {
        row()
            .gap(0.6 * dep_tile)
            .child(split_flap(&s.departures[r * 3], t))
            .child(split_flap(&s.departures[r * 3 + 1], t))
            .child(split_flap(&s.departures[r * 3 + 2], t))
    };
    let departures = col()
        .gap(0.3 * dep_tile)
        .w(420.0)
        .child(
            row()
                .gap(0.6 * dep_tile)
                .child(dep_head("Time", 5))
                .child(dep_head("Destination", 8))
                .child(dep_head("Status", 8)),
        )
        .child(dep_row(s, &t, 0))
        .child(dep_row(s, &t, 1))
        .child(dep_row(s, &t, 2))
        .child(dep_row(s, &t, 3));

    // beUI's marquee demo: the partner logos looping leftwards on the
    // default 25 s lap — each pill is beUI's own usage example styling
    // (h-12 rounded-full border bg-card px-6 text-sm font-medium), wrapped
    // in the strip's edge fade and pause-on-hover.
    let strip = marquee(
        &s.strip,
        LOGOS
            .iter()
            .map(|logo| {
                el().key(*logo)
                    .h(48.0)
                    .px(24.0)
                    .radius(24.0)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .center_y()
                    .child(text(*logo).font(type_::LABEL).color(t.text))
            })
            .collect::<Vec<El>>(),
    )
    .w(420.0);

    // beUI's wave-reveal usage example: the invite card — Send invite runs
    // the wave into the sent screen, Done runs it back. The wave leaves from
    // the buttons' corner of the card (beUI resolves the pressed button's
    // own box; the port's normalized source point stands in for it).
    let invite = wave_reveal(
        &s.wave,
        col()
            .padding(20.0)
            .gap(12.0)
            .child(text("Invite your team").font(type_::LABEL).color(t.text))
            .child(button(
                "Send invite",
                Button::new(),
                |s: &mut State| {
                    s.revealed = true;
                    s.wave.set(true);
                },
                &t,
            )),
        col()
            .padding(20.0)
            .gap(12.0)
            .child(text("Invite sent").font(type_::LABEL).color(t.text))
            .child(button(
                "Done",
                Button::new().variant(ButtonVariant::Ghost),
                |s: &mut State| {
                    s.revealed = false;
                    s.wave.set(false);
                },
                &t,
            )),
    )
    .w(288.0)
    .h(132.0)
    .radius(16.0)
    .border(1.0, t.card_border);

    // beUI's action-swap usage example: the deploy button — each press
    // advances Idle → Building… → Deployed → Idle with the roll animation,
    // the pill gliding to each label's own width on the layout spring (the
    // component's signature read).
    const DEPLOY: [&str; 3] = ["Deploy", "Building…", "Deployed"];
    let deploy = action_swap(
        ActionSwap::new(
            DEPLOY
                .iter()
                .enumerate()
                .map(|(i, label)| SwapItem::new(format!("deploy-{i}"), *label))
                .collect::<Vec<SwapItem>>(),
        )
        .key("deploy")
        .value(s.deploy.min(DEPLOY.len() - 1))
        .animation(s.deploy_animation),
        |s: &mut State, next: usize| {
            s.deploy = next;
        },
        &t,
    );

    // beUI's CTA demo: Save spends a beat loading — the pill disables, the
    // spinner mounts and the label cascades to "Saving…" — then lands on
    // Saved; pressing it again returns to idle. The beat is the poll's own
    // (beUI's setTimeout). Beside it the metallic pill carries its chrome
    // rim and its traveling reflection, drifting 0 % → 13 % → 0 % over 8 s.
    let save = stateful_button(
        StatefulButton::new("Save")
            .key("save")
            .state(s.cta_state)
            .loading_text("Saving…")
            .success_text("Saved")
            .error_text("Failed"),
        |s: &mut State| match s.cta_state {
            CtaState::Idle => {
                s.cta_state = CtaState::Loading;
                s.cta_armed = true;
            }
            CtaState::Success | CtaState::Error => {
                s.cta_state = CtaState::Idle;
                s.cta_armed = false;
                s.cta_since = None;
            }
            CtaState::Loading => {}
        },
        &t,
    );
    let chrome = metallic_button(
        &s.metallic,
        col().child(text("Deploy").font(type_::LABEL).color(Color::WHITE)),
        &t,
    )
    .w(200.0)
    .h(40.0);
    let cta = row()
        .gap(12.0)
        .center_y()
        .w(420.0)
        .child(save)
        .child(chrome);

    // beUI's tilt-card usage example: the Premium card — w-[280px] border
    // bg-card p-8, the uppercase eyebrow, the 2xl title, the sm description —
    // leaning toward the pointer with the glare tracking it. The pointer
    // drive is live (the SPRING_MOUSE follow needs no poll); the snapshot
    // scene parks a pose so the tilt reads in a still.
    let tilt_demo = tilt_card(
        &s.tilt,
        col()
            .w_full()
            .gap(8.0)
            .child(
                text("PREMIUM")
                    .font(TextStyle::new(12.0, 500.0).tracking(0.8))
                    .color(t.text_secondary),
            )
            .child(
                text("Tilt me")
                    .font(TextStyle::new(24.0, 500.0))
                    .color(t.text),
            )
            .child(
                text("Move your cursor across the card to see 3D tilt + glare.")
                    .font(TextStyle::new(14.0, 400.0))
                    .color(t.text_secondary)
                    .wrap(),
            ),
        &t,
    )
    .w(280.0)
    .fill(t.card)
    .border(1.0, t.card_border)
    .px(32.0)
    .py(32.0);

    // beUI's toast usage example: trigger pills push into the store and the
    // stack renders the newest pill with two ghost layers tucked behind it,
    // fanning out into a list while someone reads it. The deploy toast is
    // beUI's toast.promise — loading spins until the poll's beat settles it
    // into success, a fresh countdown carrying it out.
    let toast_triggers = row()
        .gap(8.0)
        .center_y()
        .child(
            button(
                "Save changes",
                Button::new(),
                |s: &mut State| {
                    s.toasts.success("Changes saved");
                },
                &t,
            )
            .key("toast-save"),
        )
        .child(
            button(
                "Deploy core",
                Button::new().variant(ButtonVariant::Secondary),
                |s: &mut State| {
                    let id = s.toasts.loading("Deploying warp core…");
                    s.toasts
                        .set_description(&id, "This one settles on its own.");
                    s.toast_load = Some(id);
                    s.toast_since = None;
                },
                &t,
            )
            .key("toast-deploy"),
        )
        .child(
            button(
                "Send draft",
                Button::new().variant(ButtonVariant::Secondary),
                |s: &mut State| {
                    s.toasts.push(
                        Toast::new("Draft sent to Fleet")
                            .description("Sent 09:41 from Gate 7 — press Undo to take it back.")
                            .action(ToastAction::new("Undo")),
                    );
                },
                &t,
            )
            .key("toast-draft"),
        )
        .child(
            button(
                "Dismiss all",
                Button::new().variant(ButtonVariant::Ghost),
                |s: &mut State| s.toasts.clear(),
                &t,
            )
            .key("toast-clear"),
        );
    let toasts = col()
        .gap(16.0)
        .items_center()
        .child(toast_triggers)
        .child(toast_stack(
            &s.toasts,
            ToastStack::new(),
            |s: &mut State, id| s.toasts.dismiss(id),
            |s: &mut State, press: ToastPress| {
                // beUI's Undo: the action pill closes the toast and the
                // demo confirms the restore with a fresh info toast.
                if !press.cancel {
                    s.toasts.info("Draft restored");
                }
            },
            &t,
        ));

    // beUI's sortable-list usage example: the studio priorities board — the
    // eyebrow/title/count header, the four task rows with their tinted icon
    // discs and the undo pill. The order lives in the caller-owned store and
    // every change routes back through SortableMsg — and unlike the toast
    // board, no poll drives any of it: the shuffle is event-lane only (the
    // drag follow and the layout glide are Live bindings and .motion). The
    // count re-reads the store each build, so it tracks the moves.
    let tasks_header = row()
        .key("tasks-header")
        .w(448.0)
        .px(4.0)
        .items_end()
        .child(
            col()
                .key("tasks-heading")
                .gap(4.0)
                .grow(1.0)
                .shrink_by(0.0)
                .child(
                    text("IN THE STUDIO")
                        .key("tasks-eyebrow")
                        .font(EYEBROW_FONT)
                        .color(t.text_secondary),
                )
                .child(
                    text("Make room for what matters.")
                        .key("tasks-title")
                        .font(TASK_TITLE_FONT)
                        .color(t.text),
                ),
        )
        .child(
            text(format!("{:02} tasks", s.tasks.ids().len()))
                .key("tasks-count")
                .font(COUNT_FONT)
                .color(t.text_secondary),
        );
    let tasks_section = col()
        .key("tasks-section")
        .gap(20.0)
        .items_center()
        .child(tasks_header)
        .child(sortable_list(
            &s.tasks,
            SortableList::new().key("tasks"),
            |s: &mut State, msg| match msg {
                SortableMsg::Order(next) => {
                    s.tasks.set_order(next);
                }
                SortableMsg::DragStart { id } => s.tasks.begin_drag(&id),
                SortableMsg::DragEnd { id, before } => s.tasks.end_drag(&id, before),
                SortableMsg::KeyMove { id, dir } => {
                    s.tasks.move_item(&id, dir);
                }
                SortableMsg::Undo => {
                    s.tasks.undo();
                }
            },
            move |index, id| task_row(index, id, &t),
            &t,
        ));

    let loaders = row()
        .gap(16.0)
        .center_y()
        .child(loader(Loader::new(), &t).key("loader-spinner"))
        .child(loader(Loader::new().variant(LoaderVariant::Dots), &t).key("loader-dots"))
        .child(loader(Loader::new().variant(LoaderVariant::Bars), &t).key("loader-bars"))
        .child(
            loader(
                Loader::new().variant(LoaderVariant::DotMatrix).size(28.0),
                &t,
            )
            .key("loader-matrix"),
        )
        .child(loader(Loader::new().variant(LoaderVariant::Comet), &t).key("loader-comet"))
        .child(loader(Loader::new().variant(LoaderVariant::Helix), &t).key("loader-helix"))
        .child(loader(Loader::new().variant(LoaderVariant::Newton), &t).key("loader-newton"))
        .child(
            loader(Loader::new().variant(LoaderVariant::Dither).size(24.0), &t)
                .key("loader-dither"),
        )
        .child(loader(Loader::new().color(t.accent).size(40.0), &t).key("loader-accent"));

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
            )
            .key("card-static"),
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
            .key("card-interactive")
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

    // beUI's range-slider usage example: the drag-the-handle row — the
    // prompt and the count re-reading the caller's value above the slider
    // (the caller owns the value; the lanes live in the store). Sound is the
    // port's one deferred lane, so the demo carries the silent read.
    let range_demo = col()
        .key("range-demo")
        .gap(12.0)
        .w(384.0)
        .child(
            row()
                .key("range-header")
                .w_full()
                .items_center()
                .child(
                    text("Drag the handle")
                        .key("range-prompt")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .grow(1.0),
                )
                .child(
                    text(format!("{}", s.range))
                        .key("range-count")
                        .font(type_::BODY)
                        .color(t.text),
                ),
        )
        .child(range_slider(
            &s.slider,
            RangeSlider::new()
                .value(s.range)
                .step(5.0)
                .width(384.0)
                .label("Value"),
            |s: &mut State, v| s.range = v,
            &t,
        ));

    // beUI's arc-picker usage example: the curve-side fieldset over the
    // time-of-day wheel — the caller owns the value and the side, the
    // lanes live in the store (unlike the toast board, no poll drives any
    // of it). The demo carries beUI's own knobs (radius 260, nine shown,
    // 48 pt rows over the 576 pt preview width).
    let arc_options = ARC_TIMES
        .iter()
        .map(|(value, label)| ArcPickerOption::new(*value, *label))
        .collect::<Vec<ArcPickerOption>>();
    let arc_sides = [
        ("Top", ArcPickerSide::Top),
        ("Bottom", ArcPickerSide::Bottom),
        ("Left", ArcPickerSide::Left),
        ("Right", ArcPickerSide::Right),
    ];
    let mut arc_fieldset = row().key("arc-fieldset").gap(8.0).items_center();
    for (label, side) in arc_sides {
        arc_fieldset = arc_fieldset.child(
            button(
                label,
                Button::new()
                    .size(ButtonSize::Small)
                    .variant(if s.arc_side == side {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    }),
                move |s: &mut State| s.arc_side = side,
                &t,
            )
            .key(format!("arc-side-{label}")),
        );
    }
    let arc_demo = col()
        .key("arc-demo")
        .gap(12.0)
        .items_center()
        .w(576.0)
        .child(arc_fieldset)
        .child(arc_picker(
            &s.arc,
            ArcPicker::new()
                .options(arc_options)
                .value(s.arc_value.clone())
                .side(s.arc_side)
                .radius(260.0)
                .visible_count(9.0)
                .item_height(48.0)
                .label("Time of day"),
            |s: &mut State, value| s.arc_value = value,
            &t,
        ))
        .child(
            text(if s.arc_side.horizontal() {
                "Drag horizontally, scroll or use the arrow keys."
            } else {
                "Drag vertically, scroll or use the arrow keys."
            })
            .key("arc-hint")
            .font(COUNT_FONT)
            .color(t.text_secondary),
        );

    // beUI's scroll-animation usage example: the smooth-scroll box (beUI's
    // root={false} preview — the sections and the scroll-top button, trimmed
    // to fifteen sections so the two reveal cards split the fold) with the
    // kit's other pieces mounted against the same store: the reading bar
    // over the box top, the parallax pill drifting through its transit, and
    // the scroll-to buttons — one gliding to the top, one centring the tail
    // reveal.
    let scroll_content = col()
        .key("scroll-content")
        .w_full()
        .child(scroll_section(0, &t))
        .child(scroll_section(1, &t))
        .child(scroll_reveal(
            &s.reveal_head,
            ScrollReveal::new().key("scroll-head").root("scroll-box"),
            scroll_reveal_card("scroll-head-card", "Revealed in view", &t),
        ))
        .children((2..7).map(|i| scroll_section(i, &t)))
        .child(
            row()
                .key("scroll-stage")
                .w_full()
                .h(SCROLL_STAGE_H)
                .child(
                    el().key("scroll-stage-back")
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h(SCROLL_STAGE_H)
                        .radius(16.0)
                        .fill(t.control_track.alpha(0.4)),
                )
                .child(
                    parallax(
                        &s.scroll,
                        Parallax::new().key("scroll-drift").speed(0.5),
                        el().key("scroll-drift-pill")
                            .size(120.0, 36.0)
                            .radius(18.0)
                            .center()
                            .fill(t.accent)
                            .child(text("Parallax").font(type_::BODY).color(t.on_accent)),
                    )
                    .absolute(132.0, 12.0),
                ),
        )
        .children((7..13).map(|i| scroll_section(i, &t)))
        .child(scroll_reveal(
            &s.reveal_tail,
            ScrollReveal::new().key("scroll-reveals").root("scroll-box"),
            scroll_reveal_card("scroll-tail-card", "Revealed on scroll", &t),
        ))
        .children((13..15).map(|i| scroll_section(i, &t)));

    let scroll_demo = col()
        .key("scroll-demo")
        .gap(12.0)
        .w(SCROLL_BOX_W)
        .child(
            text("Scroll the box")
                .key("scroll-prompt")
                .font(type_::BODY)
                .color(t.text_secondary),
        )
        .child(
            col()
                .key("scroll-box-wrap")
                .w(SCROLL_BOX_W)
                .h(SCROLL_BOX_H)
                .child(scroll_area(
                    &s.scroll,
                    ScrollArea::new()
                        .key("scroll-box")
                        .width(SCROLL_BOX_W)
                        .height(SCROLL_BOX_H),
                    scroll_content,
                ))
                .child(
                    scroll_progress_bar(&s.scroll, ScrollProgress::new().key("scroll-bar"), &t)
                        .absolute(0.0, 0.0),
                ),
        )
        .child(
            row()
                .key("scroll-actions")
                .gap(8.0)
                .child(scroll_to::<State>(
                    &s.scroll,
                    ScrollTo::new()
                        .key("scroll-top")
                        .target(ScrollTarget::Px(0.0))
                        .variant(ButtonVariant::Secondary),
                    "Back to top",
                    &t,
                ))
                .child(scroll_to::<State>(
                    &s.scroll,
                    ScrollTo::new()
                        .key("scroll-jump")
                        .target(ScrollTarget::Key("scroll-reveals".into()))
                        .variant(ButtonVariant::Secondary),
                    "Reveals",
                    &t,
                )),
        );

    // beUI's adaptive-stepper usage example: the guests wheel (beUI's
    // preview verbatim — the 0..3 range parked on 2, the "Guests" name) over
    // the expandable-control pair (beUI's preview verbatim: the
    // Notifications pill with the bell glyph and the React chip with the
    // cross action). The caller owns the value and both expanded flags; the
    // lanes live in the store — unlike the toast board, no poll drives any
    // of it (the morphs and the width glides are Live bindings and
    // declarative relayouts).
    let stepper_demo = col()
        .key("stepper-demo")
        .gap(24.0)
        .items_center()
        .child(adaptive_stepper(
            &s.stepper,
            AdaptiveStepper::new()
                .value(s.stepper_value)
                .min(0.0)
                .max(3.0)
                .label("Guests"),
            |s: &mut State, v| s.stepper_value = v,
            &t,
        ))
        .child(
            row()
                .key("expandable-row")
                .gap(12.0)
                .items_center()
                .child(expandable_button(
                    ExpandableButton::new(bell_icon("gallery-bell", t.text), "Notifications")
                        .key("gallery-expandable")
                        .expanded(s.notif_open),
                    |s: &mut State, open| s.notif_open = open,
                    &t,
                ))
                .child(expandable_chip(
                    ExpandableChip::new(
                        "React",
                        cross_icon("gallery-x", t.text_secondary),
                        "Remove React",
                    )
                    .key("gallery-chip")
                    .expanded(s.chip_open),
                    |s: &mut State, open| s.chip_open = open,
                    |s: &mut State| s.chip_open = false,
                    &t,
                )),
        );

    // beUI's tooltip usage example: the placements compass (beUI's preview
    // verbatim — four pill buttons around the cross, "More context" on each
    // with its arrow), one shared store for the whole grid (one label at a
    // time, the next opening instantly while the window is warm). The caller
    // owns the pin; the snapshot scene pins the top label open.
    let tip_pill = |key: &str, label: &str, glyph: El, side: Side| {
        tooltip(
            Tooltip::new(
                row()
                    .size(80.0, 40.0)
                    .radius(20.0)
                    .border(1.0, t.card_border)
                    .fill(t.card)
                    .center()
                    .gap(6.0)
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .hover_fill(t.hover)
                    .child(glyph)
                    .child(text(label).font(TIP_PILL_TEXT).color(t.text)),
                text("More context").font(TIP_TEXT).color(t.text),
            )
            .key(key)
            .side(side)
            .arrow(true)
            .open(if s.tip_pinned && key == "gallery-tip-top" {
                Some(true)
            } else {
                None
            }),
            &s.tips,
            |_: &mut State, _| {},
            &t,
        )
    };
    let blank_cell = || el().size(80.0, 40.0);
    let tips_grid = col()
        .key("tips-grid")
        .gap(20.0)
        .child(
            row()
                .key("tips-row-top")
                .gap(12.0)
                .child(blank_cell())
                .child(tip_pill(
                    "gallery-tip-top",
                    "Top",
                    arrow_glyph("gallery-tip-arrow-up", Compass::Up, t.text_secondary),
                    Side::Top,
                ))
                .child(blank_cell()),
        )
        .child(
            row()
                .key("tips-row-mid")
                .gap(12.0)
                .child(tip_pill(
                    "gallery-tip-left",
                    "Left",
                    arrow_glyph("gallery-tip-arrow-left", Compass::Left, t.text_secondary),
                    Side::Left,
                ))
                .child(blank_cell())
                .child(tip_pill(
                    "gallery-tip-right",
                    "Right",
                    arrow_glyph("gallery-tip-arrow-right", Compass::Right, t.text_secondary),
                    Side::Right,
                )),
        )
        .child(
            row()
                .key("tips-row-bottom")
                .gap(12.0)
                .child(blank_cell())
                .child(tip_pill(
                    "gallery-tip-bottom",
                    "Bottom",
                    arrow_glyph("gallery-tip-arrow-down", Compass::Down, t.text_secondary),
                    Side::Bottom,
                ))
                .child(blank_cell()),
        );
    let tips_demo = col()
        .key("tips-demo")
        .gap(12.0)
        .items_center()
        .child(
            text("Hover the compass")
                .key("tips-prompt")
                .font(type_::BODY)
                .color(t.text_secondary),
        )
        .child(tips_grid)
        .child(
            text("Hover or focus. Press Esc to dismiss.")
                .key("tips-caption")
                .font(TIP_TEXT)
                .color(t.text_secondary),
        );

    col().w_full().h_full().fill(t.bg).child(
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
            .child(
                row().gap(24.0).center_y().child(fields).child(input(
                    Input::new()
                        .placeholder("Invite code")
                        .label("Invite code")
                        .width(Some(220.0)),
                    &s.invite,
                    |s: &mut State| &mut s.invite,
                    |_: &mut State, _| {},
                    &t,
                )),
            )
            .child(prefs)
            .child(crew)
            .child(deck)
            .child(trails)
            .child(pages)
            .child(alerts)
            .child(details)
            .child(rows)
            .child(media)
            .child(history)
            .child(numbers)
            .child(reveal)
            .child(departures)
            .child(strip)
            .child(invite)
            .child(deploy)
            .child(cta)
            .child(tilt_demo)
            .child(grid)
            .child(loaders)
            .child(cards)
            .child(toasts)
            .child(tasks_section)
            .child(range_demo)
            .child(arc_demo)
            .child(scroll_demo)
            .child(stepper_demo)
            .child(tips_demo),
    )
}

fn main() {
    rune::run(AppSpec::<State> {
        poll: Some(flap_poll),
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
            ("square", |s: &mut State| s.ratio_pick = 1),
            ("portrait", |s: &mut State| s.ratio_pick = 2),
            ("count", |s: &mut State| s.num = 987_654),
            ("berth", |s: &mut State| s.code = 1),
            ("dock", |s: &mut State| s.code = 2),
            ("cascade", |s: &mut State| s.phrase = 1),
            ("departures", |s: &mut State| {
                s.dep_board = 1;
                s.dep_last = 0.0;
                set_departures(s);
            }),
            ("revealed", |s: &mut State| {
                s.revealed = true;
                s.wave.set(true);
            }),
            ("deploy", |s: &mut State| {
                s.deploy = 1;
                s.deploy_animation = SwapAnimation::Blur;
            }),
            ("deployed", |s: &mut State| {
                s.deploy = 2;
                s.deploy_animation = SwapAnimation::Cascade;
            }),
            ("cta-loading", |s: &mut State| {
                s.cta_state = CtaState::Loading;
                s.cta_armed = false;
            }),
            ("cta-success", |s: &mut State| {
                s.cta_state = CtaState::Success
            }),
            ("cta-error", |s: &mut State| s.cta_state = CtaState::Error),
            ("tilt", |s: &mut State| {
                // The Premium card parked mid-tilt: a virtual pointer at
                // 80 % / 22 % of the 280 pt card — ry = 0.30 × 6°, rx =
                // 0.28 × 6° — with the glare riding it (pose marks the
                // pointer as moved, so the layout lane's centre seed backs
                // off).
                s.tilt.pose(
                    0.28 * 6.0_f32.to_radians(),
                    0.30 * 6.0_f32.to_radians(),
                    [24.0, -158.0],
                );
            }),
            ("toast", |s: &mut State| {
                // The closed stack: the newest pill in front, two ghost
                // layers tucked behind it. Infinite durations pin the
                // seeds — the snapshot clock would otherwise retire them
                // at the 4 s default.
                s.toasts
                    .push(Toast::new("Manifest updated").duration(f64::INFINITY));
                s.toasts.push(
                    Toast::new("Gate 7 is crowded")
                        .status(ToastStatus::Warning)
                        .duration(f64::INFINITY),
                );
                s.toasts.push(
                    Toast::new("Changes saved")
                        .status(ToastStatus::Success)
                        .duration(f64::INFINITY),
                );
            }),
            ("toast-open", |s: &mut State| {
                // beUI's focus path: opened by hand, the stack fans out
                // into rows — three here, the stack's maxVisible.
                s.toasts
                    .push(Toast::new("Manifest updated").duration(f64::INFINITY));
                s.toasts.push(
                    Toast::new("Draft sent to Fleet")
                        .description("Sent 09:41 from Gate 7.")
                        .action(ToastAction::new("Undo"))
                        .duration(f64::INFINITY),
                );
                s.toasts.push(
                    Toast::new("Changes saved")
                        .status(ToastStatus::Success)
                        .duration(f64::INFINITY),
                );
                s.toasts.set_opened(true);
            }),
            ("toast-loading", |s: &mut State| {
                // The spinner pill: loading never counts down, and the
                // beat stays disarmed in a snapshot so it holds.
                s.toasts.loading("Deploying warp core…");
            }),
            ("sortable-moved", |s: &mut State| {
                // The board after a keyboard move: the build row spliced to
                // the top, beUI's moved announcement live and the undo pill
                // lit with its snapshot.
                s.tasks.move_item("build", MoveDirection::First);
            }),
            ("range-slider", |s: &mut State| {
                // The demo parked at 65: the thumb and the fill ride the
                // caller-owned value through the store's lanes, and a fresh
                // mount lands at its value at once.
                s.range = 65.0;
            }),
            ("arc-picker", |s: &mut State| {
                // The wheel parked on Sunset, bowing right: the bracket and
                // the labels ride the caller-owned value through the
                // store's lanes, and a fresh mount lands at its value at
                // once.
                s.arc_value = "sunset".to_string();
            }),
            ("scroll-end", |s: &mut State| {
                // The kit parked at the box's end: the mount park glides the
                // box there before the first draw (the tilt pose's snapshot
                // knob), the tail reveal is parked shown and the bar fills.
                s.scroll.park_at(SCROLL_MAX);
                s.reveal_head.park(true);
                s.reveal_tail.park(true);
            }),
            ("stepper-max", |s: &mut State| {
                // The wheel parked on the top edge: the pill stretches
                // across the freed slot and the plus slides under it (the
                // caller-owned value through the store's lanes; a fresh
                // mount lands at its value at once).
                s.stepper_value = 3.0;
            }),
            ("expandable-open", |s: &mut State| {
                // Both controls revealed: the pill carries its label, the
                // chip's action button sits in its 32 pt slot.
                s.notif_open = true;
                s.chip_open = true;
            }),
            ("tooltip-open", |s: &mut State| {
                // beUI's placements preview with the top label pinned open:
                // the surface rides 8 pt above the Top pill, its arrow poking
                // 5 pt past the surface's bottom edge, and the store holds no
                // hover (the pin shows it without one).
                s.tip_pinned = true;
            }),
            ("reduced-motion", |s: &mut State| {
                set_reduced_motion(s, true)
            }),
            ("timeline-scroll", |s: &mut State| {
                s.tl_scroll = 2.5 * 305.312
            }),
            ("table-sorted", |s: &mut State| {
                s.table_sort = SortState::asc("crate");
                s.table_rows.sort_by(|a, b| a[0].cmp(&b[0]));
            }),
            ("table-loading", |s: &mut State| s.table_loading = true),
        ],
        ..AppSpec::new("beUI Gallery", (640.0, 920.0), State::default, view)
    });
}

/// beUI's preview pill copy (`text-xs font-medium` — 12/500 on the 16 px line).
const TIP_PILL_TEXT: TextStyle = TextStyle {
    size: 12.0,
    weight: 500.0,
    line_height: 16.0,
    tracking: 0.0,
    ..type_::BODY
};
/// beUI's tooltip surface copy (the same ramp the component's content rides;
/// the gallery mirrors the surface's `text-xs`).
const TIP_TEXT: TextStyle = TIP_PILL_TEXT;

/// The compass the preview's arrow glyphs point to.
#[derive(Clone, Copy)]
enum Compass {
    Up,
    Right,
    Down,
    Left,
}

/// beUI's preview arrow (`ArrowUp` … `ArrowLeft` at `size-3.5`), rebuilt from
/// a stem and a chevron head so it never depends on font glyphs — built
/// pointing up and turned about its own centre for the rest.
fn arrow_glyph(key: &str, dir: Compass, color: Color) -> El {
    // A 14 × 14 box: the head's two arms pivot at their centres, the stem
    // drops from under the notch.
    let arm = |k: String, x: f32, rad: f32| {
        el().key(k)
            .absolute(x, 3.4)
            .size(5.6, 1.6)
            .radius(0.8)
            .fill(color)
            .rotate(rad)
    };
    let up = el()
        .key(format!("{key}.up"))
        .size(14.0, 14.0)
        .child(arm(format!("{key}.l"), 1.6, -std::f32::consts::FRAC_PI_4))
        .child(arm(format!("{key}.r"), 6.8, std::f32::consts::FRAC_PI_4))
        .child(
            el().key(format!("{key}.stem"))
                .absolute(6.2, 5.4)
                .size(1.6, 6.0)
                .radius(0.8)
                .fill(color),
        );
    let turned = match dir {
        Compass::Up => up,
        Compass::Right => up.rotate(std::f32::consts::FRAC_PI_2),
        Compass::Down => up.rotate(std::f32::consts::PI),
        Compass::Left => up.rotate(3.0 * std::f32::consts::FRAC_PI_2),
    };
    el().key(key).size(14.0, 14.0).child(turned)
}
