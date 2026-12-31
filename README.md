# beUI × Rune

A port of [beUI](https://beui.dev)'s animated React component collection to
[Rune](https://github.com/anomalyco/rune) — Anomaly's GPU-rendered, cross-platform
Rust UI framework (macOS, Windows, Linux, iOS, Android, web).

Same copy-paste philosophy as beUI: every component is a small, readable Rust
function you lift into your `view` and tune. No framework lock-in, no widgets to
fight — the code is yours.

## Status

The framework dependency is pinned to Rune's `dev` branch at rev
`5829e585` (Rune is pre-release and its API moves; bump the rev in the root
`Cargo.toml` deliberately, not incidentally).

32 beUI components are ported and behavior-validated against that exact rev:
`cargo check -p gallery` is clean and `cargo test -p beui` passes 153/153 unit
tests plus 3 doctests, including headless `Runtime` tests that press elements
and assert state and motion travel.

| Layer | State |
| --- | --- |
| Workspace, toolchain pin, theme tokens, spring presets | Done, validated |
| `Button` (4 variants, 3 sizes, disabled, springy press) | Ported, validated |
| `Switch` (checked, disabled, springy knob travel) | Ported, validated |
| `Checkbox` (accent fill, popping two-stroke check mark, mixed state) | Ported, validated |
| `Radio Group` (per-option circles, dot pop, a11y rows) | Ported, validated |
| `Badge` (variants, status dot, width springs on label change) | Ported, validated |
| `Input` (focus-within ring, invalid danger border, disabled dim) | Ported, validated |
| `Avatar Group` (overlap stack, hover pop + paint-order lift, +N chip) | Ported, validated |
| `Tabs` (shared-layout pill flight) | Ported, validated |
| `Breadcrumb` (shared-layout page pill, static overflow ellipsis) | Ported, validated |
| `Pagination` (shared-layout accent pill, prev/next arrows) | Ported, validated |
| `Card` (outlined/muted, interactive press, selected ring) | Ported, validated |
| `Alert` (variants, enter/exit fold, icon swap, dismiss) | Ported, validated |
| `Collapsible` (0 ↔ auto height, chevron turn) | Ported, validated |
| `Accordion` (bouncy single-open stack) | Ported, validated |
| `Aspect Ratio` (animated frame, cover-cropped image) | Ported, validated |
| `Table` (virtual rows, sort, selection, skeletons, end-reached) | Ported, validated |
| `Theme Toggle` (sun/moon blur swap, native colour springs) | Ported, validated |
| `Loader` (8 of beUI's 17 variants on looping primitives) | Ported, validated |
| `Timeline` (snap-scrolling card stage, year parallax, gap ticks) | Ported, validated |
| `Number Animation` (rolling ticker + digit swap) | Ported, validated |
| `Text Animation` (text reveal + text cascade) | Ported, validated |
| `Marquee` (Live offset loop, edge fade, pause on hover) | Ported, validated |
| `Split-Flap` (caller-owned drum board, 3D flaps, departures demo) | Ported, validated |
| `Wave Reveal` (two-screen colour wave, caller clock + `Live` lanes) | Ported, validated |
| `Action Swap` (blur, cascade and roll variants) | Ported, validated |
| `Animated CTA Buttons` (stateful button + metallic shimmer) | Ported, validated |
| `Tilt Card` (pointer-driven 3D lean + glare) | Ported, validated |
| `Animated Toast Stack` (timer store, fan-out, swipe dismiss) | Ported, validated |
| `Sortable List` (handle drag, `Live` glide, keyboard reorder) | Ported, validated |
| `Range Slider` (smoothed thumb, `live_w_frac` fill, keyboard map) | Ported, validated |
| `Arc Picker` (radial wheel, bracket frame, drag/wheel/keyboard) | Ported, validated |
| `Scroll Animation` (progress, parallax, scroll-to, reveal) | Ported, validated |
| Gallery example (window + headless snapshot scenes) | Done |
| Remaining Tier 2–4 components (Tooltip, Popover, Modal, Drawer, Shader Background, QR Code, …) | Planned — see [`docs/ROADMAP.md`](docs/ROADMAP.md) |

## Quick start

Prerequisites: Rust — `rust-toolchain.toml` pins `1.99.1`, so rustup fetches it
automatically on first command.

```sh
# interactive window
cargo run -p gallery

# headless snapshot (Rune's built-in CLI ships in debug builds)
cargo run -p gallery -- --snap target/gallery.png

# dark-theme scene
cargo run -p gallery -- --scene dark --snap target/gallery-dark.png

# component tests (Rune headless runtime: scripted pointers + frame stepping)
cargo test -p beui
```

## Layout

```
crates/beui             the component collection
  src/theme.rs          beUI tokens layered on Rune's theme
  src/motion.rs         spring presets mapped from Framer Motion
  src/button.rs         button: 4 variants, 3 sizes, disabled state
  src/switch.rs         switch: springy knob travel
  src/checkbox.rs       checkbox: popping two-stroke check mark, mixed state
  src/radio.rs          radio group: per-option dot pop
  src/badge.rs          badge: width springs on label change
  src/input.rs          input: focus-within ring, controlled TextEdit binding
  src/avatar.rs         avatar group: overlap stack, hover pop, +N chip
  src/tabs.rs           tabs: shared-layout pill flight
  src/breadcrumb.rs     breadcrumb: shared-layout page pill
  src/pagination.rs     pagination: shared-layout accent pill
  src/card.rs           card: outlined/muted shell, interactive press, ring
  src/alert.rs          alert: variants, enter/exit fold, icon swap, dismiss
  src/collapsible.rs    collapsible: animated height, chevron turn
  src/accordion.rs      accordion: bouncy single-open stack
  src/aspect_ratio.rs   aspect ratio: animated frame, cover-cropped image
  src/table.rs          table: virtual rows, sort, selection, skeletons
  src/theme_toggle.rs   theme toggle: sun/moon blur swap, colour springs
  src/loader.rs         loader: 8 looping variants
  src/timeline.rs       timeline: snap-scrolling card stage, parallax years
  src/number.rs         number animation: rolling ticker + digit swap
  src/text.rs           text animation: text reveal + text cascade
  src/marquee.rs        marquee: Live offset loop, edge fade, pause on hover
  src/split_flap.rs     split-flap: caller-owned drum board, 3D flaps
  src/wave_reveal.rs    wave reveal: two-screen colour wave, Live lanes
  src/action_swap.rs    action swap: blur, cascade and roll variants
  src/cta.rs            CTA buttons: state machine + metallic shimmer
  src/tilt.rs           tilt card: pointer-driven 3D lean + glare
  src/toast.rs          toast stack: timer store, drag dismiss
  src/sortable.rs       sortable list: handle drag + reorder glide
  src/range_slider.rs   range slider: smoothed thumb + fill
  src/arc_picker.rs     arc picker: radial wheel + bracket frame
  src/scroll.rs         scroll animation: progress, parallax, reveals
examples/gallery        demo app: window + headless scenes
docs/ROADMAP.md         component-by-component port plan with Rune API mappings
```

## Porting notes (React → Rune)

- React function components → `view(s: &State, cx: &mut Cx<State>) -> El`
  functions; the builder pattern replaces JSX.
- Framer Motion springs → Rune `Spring { duration, bounce }` — the same
  perceptual model (upstream even ships `Spring::from_motion`); presets live in
  `crates/beui/src/motion.rs`.
- Clock-driven components (`marquee`, `split_flap`, `wave_reveal`, `toast`,
  `cta`, `arc_picker`) keep their clock in a caller-owned state object: the
  view renders it, handlers call `set`, and the app poll calls `tick(now, tx)`
  every frame.
- Reduced motion comes from Rune's `cx.reduced_motion(...)` gate; the gallery
  wires it and mirrors it into the clock-driven stores via `set_reduce_motion`.
- Tailwind tokens → a small token layer over `tok::theme`
  (`crates/beui/src/theme.rs`); Rune's base themes stay platform-aware.
- Headless testing (the Motion + Testing Library equivalent): Rune's `Runtime`
  lets tests press elements and step frames; debug builds expose `--snap`,
  `--tree`, and `--scene` CLI flags for visual regression snapshots.

## Attribution

- [beUI](https://beui.dev) — source of the component designs and interaction
  language; check beUI's license before redistributing derived designs
  commercially.
- [Rune](https://github.com/anomalyco/rune) by Anomaly — MIT.
