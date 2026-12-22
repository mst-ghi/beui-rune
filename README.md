# beUI × Rune

A port of [beUI](https://beui.dev)'s animated React component collection to
[Rune](https://github.com/anomalyco/rune) — Anomaly's GPU-rendered, cross-platform
Rust UI framework (macOS, Windows, Linux, iOS, Android, web).

Same copy-paste philosophy as beUI: every component is a small, readable Rust
function you lift into your `view` and tune. No framework lock-in, no widgets to
fight — the code is yours.

## Status

Early scaffold. The framework dependency is pinned to Rune's `dev` branch at rev
`5829e585` (Rune is pre-release and its API moves; bump the rev in the root
`Cargo.toml` deliberately, not incidentally).

The scaffold is compile- and behavior-validated against that exact rev:
`cargo check` is clean and `cargo test -p beui` passes 12/12, including headless
`Runtime` tests that press elements and assert spring travel.

| Layer | State |
| --- | --- |
| Workspace, toolchain pin, theme tokens, spring presets | Done, validated |
| `Button` (4 variants, 3 sizes, disabled, springy press) | Ported, validated |
| `Switch` (checked, disabled, springy knob travel) | Ported, validated |
| `Checkbox` (accent fill, popping two-stroke check mark) | Ported, validated |
| `Radio Group` (per-option circles, dot pop, a11y rows) | Ported, validated |
| `Badge` (variants, status dot, width springs on label change) | Ported, validated |
| `Input` (focus-within ring, invalid danger border, disabled dim) | Ported, validated |
| `Avatar Group` (overlap stack, hover pop + paint-order lift, +N chip) | Ported, validated |
| Gallery example (window + headless snapshot scenes) | Done |
| Tier 1 remainder (Tabs, Card, Theme Toggle, …) | Planned — see [`docs/ROADMAP.md`](docs/ROADMAP.md) |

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
crates/beui        the component collection
  src/theme.rs     beUI tokens layered on Rune's theme
  src/motion.rs    spring presets mapped from Framer Motion
  src/button.rs    button: 4 variants, 3 sizes, disabled state
  src/switch.rs    switch: springy knob travel
  src/checkbox.rs  checkbox: popping two-stroke check mark
  src/radio.rs     radio group: per-option dot pop
  src/badge.rs     badge: width springs on label change
  src/input.rs     input: focus-within ring, controlled TextEdit binding
  src/avatar.rs    avatar group: overlap stack, hover pop, +N overflow chip
examples/gallery   demo app: window + headless scenes
docs/ROADMAP.md    component-by-component port plan with Rune API mappings
```

## Porting notes (React → Rune)

- React function components → `view(s: &State, cx: &mut Cx<State>) -> El`
  functions; the builder pattern replaces JSX.
- Framer Motion springs → Rune `Spring { duration, bounce }` — the same
  perceptual model (upstream even ships `Spring::from_motion`); presets live in
  `crates/beui/src/motion.rs`.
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
