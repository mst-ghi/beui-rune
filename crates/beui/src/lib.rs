//! beUI on Rune — the animated component collection from [beUI](https://beui.dev)
//! rebuilt with [Rune](https://github.com/anomalyco/rune), Anomaly's GPU-rendered
//! Rust UI framework.
//!
//! Same copy-paste philosophy as beUI: components are small functions returning an
//! [`rune::El`]. Lift them into your `view`, keep what you need, tune the rest.
//!
//! ```rust,ignore
//! fn view(s: &App, _: &mut rune::Cx<App>) -> rune::El {
//!     let t = beui::theme(s.dark);
//!     rune::col().center().child(
//!         beui::button("Save", beui::Button::new(), |s: &mut App| s.dirty = false, &t),
//!     )
//! }
//! ```
//!
//! Rune debug builds ship a headless CLI, so every component can be snapshotted
//! without opening a window: `cargo run -p gallery -- --snap target/gallery.png`.

#![forbid(unsafe_code)]

pub mod accordion;
pub mod action_swap;
pub mod adaptive_stepper;
pub mod alert;
pub mod arc_picker;
pub mod aspect_ratio;
pub mod avatar;
pub mod badge;
pub mod breadcrumb;
pub mod button;
pub mod card;
pub mod checkbox;
pub mod collapsible;
pub mod cta;
pub mod expandable_control;
pub mod input;
pub mod loader;
pub mod marquee;
pub mod motion;
pub mod number;
pub mod pagination;
pub mod radio;
pub mod range_slider;
pub mod scroll;
pub mod sortable;
pub mod split_flap;
pub mod switch;
pub mod table;
pub mod tabs;
pub mod text;
pub mod theme;
pub mod theme_toggle;
pub mod tilt;
pub mod timeline;
pub mod toast;
pub mod tooltip;
pub mod wave_reveal;

pub use accordion::{Accordion, AccordionItem, accordion};
pub use action_swap::{ActionSwap, SwapAnimation, SwapItem, SwapSize, SwapVariant, action_swap};
pub use adaptive_stepper::{
    AdaptiveStepper, AdaptiveStepperState, StepperLabels, adaptive_stepper, next_stepper_step,
};
pub use alert::{Alert, AlertVariant, alert};
pub use arc_picker::{ArcPicker, ArcPickerOption, ArcPickerSide, ArcPickerState, arc_picker};
pub use aspect_ratio::{AspectRatio, aspect_ratio};
pub use avatar::{Avatar, AvatarGroup, avatar_group};
pub use badge::{Badge, BadgeVariant, badge};
pub use breadcrumb::{Breadcrumb, breadcrumb};
pub use button::{Button, ButtonSize, ButtonVariant, button};
pub use card::{
    Card, CardContent, CardFooter, CardHeader, CardSize, CardVariant, card, card_content,
    card_description, card_footer, card_header, card_title,
};
pub use checkbox::{Checkbox, checkbox};
pub use collapsible::{Collapsible, collapsible};
pub use cta::{CtaState, MetallicState, StatefulButton, metallic_button, stateful_button};
pub use expandable_control::{
    ExpandableButton, ExpandableChip, bell_icon, cross_icon, expandable_button, expandable_chip,
};
pub use input::{Input, input};
pub use loader::{Loader, LoaderVariant, loader};
pub use marquee::{MarqueeDirection, MarqueeState, marquee};
pub use motion::{
    BOUNCY, QUICK, SMOOTH, SPRING_GLIDE, SPRING_LAYOUT, SPRING_MOUSE, SPRING_PRESS, SPRING_REVEAL,
    SPRING_SWAP, SPRINGY,
};
pub use number::{DigitSwap, SwapDirection, Ticker, digit_swap, ticker};
pub use pagination::{Pagination, pagination};
pub use radio::{RadioGroup, radio_group};
pub use range_slider::{RangeSlider, RangeSliderState, range_slider, snap_slider_value};
pub use scroll::{
    Parallax, ParallaxAxis, RevealAmount, ScrollArea, ScrollOrientation, ScrollProgress,
    ScrollReveal, ScrollRevealState, ScrollState, ScrollTarget, ScrollTo, parallax, scroll_area,
    scroll_progress_bar, scroll_reveal, scroll_to,
};
pub use sortable::{
    MoveDirection, SortableList, SortableMsg, SortableState, sortable_list, sortable_undo,
};
pub use split_flap::{FlapAlign, SPLIT_FLAP_CHARACTERS, SplitFlapBoard, split_flap};
pub use switch::{Switch, switch};
pub use table::{CellAlign, SortDirection, SortState, Table, TableColumn, table};
pub use tabs::{Tabs, tabs};
pub use text::{Split, TextCascade, TextReveal, YTravel, text_cascade, text_reveal};
pub use theme::{BeuiTheme, theme};
pub use theme_toggle::{ThemeToggle, theme_toggle};
pub use tilt::{TiltState, tilt_card};
pub use timeline::{Timeline, TimelineEvent, timeline};
pub use toast::{
    Toast, ToastAction, ToastPosition, ToastPress, ToastStack, ToastState, ToastStatus, toast_stack,
};
pub use tooltip::{Tooltip, TooltipShared, TooltipTiming, tooltip};
pub use wave_reveal::{DEFAULT_COLORS, WaveRevealState, WaveType, wave_reveal};
