# Port roadmap: beUI → Rune

Source collection: [beUI components](https://beui.dev/components) — React +
React Native, Motion, Tailwind, copy-paste.
Target: [Rune](https://github.com/anomalyco/rune) — Rust, GPU-rendered, pinned
to `dev` in the root `Cargo.toml`.

Tiers are ordered by the Rune capability each component leans on, so each tier
unlocks the next whole group:

1. **Tier 1 — primitives**: layout, fills, radii, spring motion.
2. **Tier 2 — in-flow motion**: per-frame animation ideas (rolling text,
   marquees, drag reorder, sliders).
3. **Tier 3 — overlays**: anchors, popups, modals, drawers, sheets.
4. **Tier 4 — custom rendering**: shaders, canvas/vector drawing, exotic
   transforms.

## Key Rune API mappings (discovered upstream at rev `5829e585`)

| beUI idea | Rune path |
| --- | --- |
| Framer Motion spring | `Spring { duration, bounce }`, `Spring::from_motion`, `motion::SNAPPY` presets |
| Hover / press styles | `El::hover_fill`, `press_fill`, `hover_border`, `press_border` |
| Shared-layout / morph transitions | `El::matched`, `El::matched_in_place`, `El::matched_motion` (see `examples/matched`) |
| Number Animation | rune-kit `RollingText` (see `examples/odometer`) |
| Frosted surfaces | `El::backdrop_blur` (see `examples/frosted-bar`) |
| Toast entrances | `Tx::instant()` + timed list (toasts in `examples/matched`) |
| Shader Background | `El::effect` + wgpu compute pipeline (see `examples/gpu-compute`) |
| Vector / QR-like drawing | `Shape`, `Path::from_svg`, `canvas` (see `examples/shapes`) |
| Overlays / popups | overlay APIs (see `examples/overlay-lab`, playground overlay story) |
| Drag & reorder | `El::on_drag`, `DragItem` (see `examples/drag-out`) |
| RTL | `El::dir`, `Cx::locale` (see `examples/web-hello`) |
| Accessibility | `.role/.label/.checked`, `Runtime::accessibility_json` (see `examples/react-port`) |
| React → Rune idiom reference | upstream `REACT.md` + `examples/react-port` |

## Tier 1 — primitives

| Component | Rune mapping | Status |
| --- | --- | --- |
| Button | builder + hover/press fills + spring | Ported (validated: compile + headless test) |
| Switch | `role("switch")` pattern from `examples/hello` | Ported (validated: compile + headless test) |
| Checkbox | `role("checkbox")` + `checked` | Ported (validated: compile + headless test) |
| Radio Group | `role("radio")` + keyed group | Ported (validated: compile + headless test) |
| Input | `text_input` (see `examples/web-hello`, `examples/todo`) | Ported (validated: compile + headless test) |
| Select / Combobox / Multi Select | field + overlay list (needs Tier 3 popup anchor) | Planned |
| Badge / Animated Badge | small `el` + scale spring on value change | Ported (validated: compile + headless test) |
| Avatar Group | `row` + negative `ml` overlap, `hover_scale` pop, `paint_order` lift | Ported (validated: compile + headless test) |
| Animated Breadcrumb | `row` + `El::matched` for the active pill | Ported (validated: compile + headless test) |
| Animated Pagination | `row` + shared-layout pill | Ported (validated: compile + headless test) |
| Tabs | `row` + `El::matched` indicator | Ported (validated: compile + headless test) |
| Card | `col` shell + part-owned insets, `hover_border` + `press_scale(0.985)`, selected ring via `box_shadow` spread | Ported (validated: compile + headless test) |
| Animated Alert | conditional keyed child + enter motion (`El::transition` + `transition_motion`, removal folds via `hold_layout`) | Ported (validated: compile + headless test) |
| Animated Collapsible | `El::animated_height_auto` (0 ↔ auto height, self-clipping while in flight, exact 0 closed), chevron turn on `SPRING_LAYOUT`, closed body kept mounted but `a11y_hidden` | Ported (validated: compile + headless test) |
| Bouncy Accordion | connected single-open card whose open row splits the stack: `El::animated_height_auto` panels, subtree `motion` for the 12 pt separation margins and 28 pt group corners, per-row chevron spring, `collapsible(false)` pin, disabled rows | Ported (validated: compile + headless test) |
| Aspect Ratio | frame box at width × width/ratio on `El::animated_height` — `SPRING_LAYOUT` for the morph, `Anim::INSTANT` for the off switch (a plain height change would still glide on the animated commit's own motion) — plus `pixels_fit(.., Fill)` re-solved against the morphing box every frame | Ported (validated: compile + headless test) |
| Table | `El::virtual_rows` + `growth` in a scroll viewport (10k-row virtualization is native), header outside the viewport sticky by construction, header/body rows on one `GridTrack` list (`fixed` widths vs `fr` remainder), sort cycled on header press with `El::sorted` on the `columnheader`, checkbox selection via the checkbox port's new `indeterminate` mixed state, pulsing skeleton rows on a `LoopSpec::opacity` loop, end-reached via `on_scroll_offset_state`; column resize/reorder, inline editing and hover menus deferred (overlay/drag — Tier 2/3) | Ported (validated: compile + headless test) |
| Theme Toggle | circular sun/moon button whose glyphs swap via keyed children + blur transitions (beUI's ActionSwapIcon `animation="blur"` on the resolved SPRING_SWAP); the page repaint is Rune's native colour springs on the theme flip — beUI's View Transition clip reveals (rectangle/circle/blinds) are window-snapshot choreography deferred to Tier 3 | Ported (validated: compile + headless test) |
| Loader | looping motion (`LoopSpec::sequence`/`rotation`, spec period scaling for `speed`) | Ported (validated: compile + headless test) |
| Timeline | `El::scroll_x` stage with `scroll_mouse_drag` + `ScrollSnapType::X_MANDATORY` / `scroll_snap_align(Center)` (drag, flick, rubber-band and settle-on-event are native scroll physics), `on_scroll_offset_state` mirrors the offset per frame for the neighbours' scale/veil, the 0.5× year parallax and the gap ticks; `on_scroll_snap` reports the settled card; cables fan deferred to the Tier 4 vector layer | Ported (validated: compile + headless test) |

## Tier 2 — in-flow motion and interaction

| Component | Rune mapping | Status |
| --- | --- | --- |
| Number Animation | the section's rolling ticker + DigitSwap: each digit is an invisible in-flow sizer plus an absolute reel of faces 0–9 shifted by `El::offset` to −digit × line on beUI's 0.9 s `ease-out` tween (`Curve::tween_proportional`), slots keyed by place from the right so "9" → "10" keeps the ones column rolling and mounts the tens beside it while "10" → "9" drops it outright, soft edge mask clamped clear of the resting cap height (rune-kit's wheel trick); DigitSwap rides the alert's `child_exit` swap idiom (±45 % slide + fade on the 0.18 s swap curve, `enter_delay(position × stagger)`, accent-tinted suffix); deferred: the count-up (`AnimatedNumber` re-renders `format(display)` every frame — Rune's `LiveText` idiom is a background-thread clock, not deterministic under the headless runtime), the viewport/mount flourishes (`startOnView`/`animateOnMount`/stagger-on-first-roll need mount memory) and the blur roll (a per-glyph filter lane) | Ported (validated: compile + headless test) |
| Text Animation | the section's two pure-motion texts — `TextReveal` + `TextCascade`: each reveal unit is a keyed box rising from beUI's 40 % y-offset on the resolved `SPRING_REVEAL` spring (text-reveal.tsx's stiffness 140 / damping 26 / mass 1.2 → `Spring::new(0.5817, −0.0030)`, the heavier-than-controls headline spring) while the text nested inside it unblurs and fades on a second lane over beUI's exact `cubic-bezier(0.16, 1, 0.3, 1)` (the lanes split because Rune's kit rules keep sliding content sharp, and one presence track per element means the fade rides the 0.9 s blur curve instead of its own 0.7 s; the 12 px default blur clamps to Rune's 4 pt Gaussian ceiling), units keyed text-occurrence per line like beUI's `${unit}-${count}` so a text change remounts only the changed words, word groups carrying their trailing whitespace through beUI's `/\S+\s*|\s+/` tokenizer (spaces as no-break glyphs), char-mode word groups sitting in their own rows inside the line's `flex_wrap` row so long lines wrap between words and not mid-word, exits instant the way React unmounts a word with no AnimatePresence, replay via the `animation_key` suffix; the cascade rides the digit-swap idiom — letters keyed char-position, a changed one exits upward (−105 %, beUI's 0.16 s ease-out) while the new one slides in from below (+105 %) on `SPRING_SWAP` with beUI's position × 0.025 s stagger held on per-letter `enter_delay`/`exit_delay`, the enter side keeping the 3 px glyph blur; deferred: the scramble (per-frame random glyph churn — live-text territory, as the count-up), the shimmer (a gradient sweep — a paint lane), the Dia piece (no mapping yet), `whileInView`/`once` (mount memory) and the `as`/`children` props (no builder mapping) | Ported (validated: compile + headless test) |
| Split-Flap | the departure board's whole drum: each tile is the four-half build — clipped static top/bottom halves, a fall flap turning forward about its bottom edge (`El::origin(0.5, 1.0)`, negative `El::rotate_x` 0 → −90° tips the top edge toward the viewer) and a land flap swinging from culled +90° down to flat about its top edge, under a 4 × font-size `El::perspective` (beUI's `perspective:4em`); faces at or past ±90° are culled, which replaces beUI's `backface-visibility: hidden` and its `setFlaps(false)` toggling (a resting fall flap lies flat over the static top showing the same glyph); the structural change the two runtimes force: beUI's tile runs its drum inside the component (Web Animations `rotateX` keyframes chained by `setTimeout`) while Rune's builders are pure functions of state, a fresh mount lands at its authored `rotate_x` at once (a rotation only animates as a *change* on a persistent element — a headless probe confirmed the mount case is instant and the change case springs — and the presence lanes and `Sequence` beats carry no rotation at all), so the drum engine lives in a caller-owned `SplitFlapBoard` whose `tick` advances the per-tile phase machines from the runtime clock and samples the pose — angles, faces, shade opacities — with the poll returning true while anything moves so the angles land as instant value changes; the motion is beUI's verbatim: the fall on its exact `cubic-bezier(0.55, 0, 1, 0.45)` ease token (documented as the curve for things that fall), the land on the hinge-specific `cubic-bezier(0.3, 0.3, 0.8, 0.6)` swing, the last flap at full pace with a 1.9 × landing kicking back 14° over the `0.55 / 0.75` bounce keyframes (shade dipping back to 0.08, the later segments linear as Web Animations defaults them), flaps before the last at 0.7 × like a drum already spinning, every pace jittered ±14 % around one by the `sin(seed · 12.9898 + step · 78.233) · 43758.5453` hash ported verbatim, tiles waiting out `delay + index × stagger`, the forward-only drum through `" ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:.,-/!?&' +"` wrapping at the end with the `target − maxFlips + 1` skip, `layout()` upper-casing/slicing/padding per `align`, mid-run retargets steering without cancelling the flap in flight, reduce-motion snapping the board, `onSettled` as a once-per-run `take_settled` edge, and the four shade lanes (fall flap to 0.4, static top 0.3 → 0, static bottom 0 → 0.25 held through the land, land flap 0.4 → 0) riding the same clock; deferred: the Web Audio tick (an audio lane the headless port does not exercise), `className`/`tileClassName` as font/colour/`tile_fill` knobs, and beUI's per-render `length ?? value.length` tile count fixed at construction | Ported (validated: compile + headless test) |
| Marquee | the section's infinite strip: two shrink-0 copies of the caller's items in one clipped row (or column) a gap apart, both bound to one shared `Live<[f32; 2]>` as `El::live_offset` — the roadmap's `Live` offset loop — driven by a caller-owned `MarqueeState` whose `tick` advances a phase clock from the poll the way the split-flap board's clock does (the structural change the two runtimes force is the same one documented there: beUI's loop is one CSS keyframe translating each track by `−100% − var(--gap)` over `speed` seconds, while Rune's `Sequence` loops carry pose beats in `'static` tables with points-sized travel and the track's own size is only known once layout has run, so an `El::on_layout_any` handler on the live track feeds the measured size into the state's shared cell and says `Tx::live_only`, and the poll turns `phase × (size + gap)` into the offset — a latest-wins live publication that never rebuilds the view); left runs `0 → −(size + gap)` and right plays the same span backwards (beUI's `animation-direction: reverse`), so the wrap lands on the identical frame the duplicate makes seamless; beUI's `mask-image` 12 % edge gradient is restated as normalized box fractions on `El::mask_fade_x` / `mask_fade_y` (no measurement needed), the duplicate is `El::inert` like beUI's `aria-hidden` + `inert` copy so pointers pass through and assistive tech reads each item once, pause-on-hover freezes the phase through an `on_hover_change_any` flag on the root, and the `reduce_motion` knob freezes the loop and drops the copy outright (beUI's `motion-reduce`); deferred: beUI's reduced-motion manual scrolling (`motion-reduce:overflow-x-auto` — a clipped Rune box has no scroll to hand-scroll) and the CSS-length `gap` string becomes a points knob | Ported (validated: compile + headless test) |
| Wave Reveal | the section's two-screen wave transition rebuilt on the caller-clock pattern the split-flap board and the marquee established: a `WaveRevealState` holds the run clock (gather 0.42 s → travel over beUI's exact `cubic-bezier(0.3, 0.1, 0.3, 1)` for the knob duration, default 1.6 s → linger 0.9 s) and `tick` publishes every overlay alpha as an analytic curve of that clock through `Live` opacity bindings — the screens crossfade across the middle of the travel, the colour band sweeps as a strip riding `El::live_offset` with its own static `mask_fade_y/x` (normalized fractions of the strip: strongest at the front, beUI's long tail behind, lead ahead) and a `linear_gradient` palette fill, a bright core strip rides the front, the edge glow is four edge strips of palette gradient fading toward the card's middle over beUI's 18 pt (beUI's rim is one conic sweep mask-composited to the frame and drifting with time — Rune's masks are single-gradient and its stops static, so the sweep and drift are Tier 4), the gather glow is a blurred disc at the source on beUI's exact alpha and scale curves, and the stage pulls to beUI's `PULL` 0.962 anchored at the source on the 0.16/1/0.3/1 ease before a hand-integrated SPRING_PRESS spring (500/30/0.6, semi-implicit Euler on the frame dt) carries it back with the overshoot; the centre type grows a curved disc instead of bands (radial palette rings, `live_scale` from the source so the front stays curved); the screens dissolve rather than wipe — beUI's masked reveal (incoming content fixed, the window growing behind the front) needs a moving mask, and the h_frac probe showed Rune's presented-box fractions shrink without clipping descendants, so the band carries the wave read and the screens ride plain opacity lanes; reduced motion is beUI's own fallback verbatim (0.2 s linear crossfade, no overlay); deferred to Tier 4: the SVG lens displacement swell, the noise ripple, the canvas particles (26 dots, 44 sparks), the masked backdrop-blur band, the conic rim sweep and hairline, the palette flow along the front, the moving-ellipse screen masks, and `sourceRef` (a normalized source point stands in for the pressed button's centre), with `onRevealComplete` returned as `take_settled` | Ported (validated: compile + headless test) |
| Action Swap | the beUI Action Swap family (blur, cascade and roll variants of one core) rebuilt on the collection's two proven swap idioms: the blur variant is the theme toggle's icon swap verbatim — a keyed layer per item, the incoming one arriving through an insertion transition (2 px blur + 0.9 scale for text, 2 px + 0.25 for icons) on the `SPRING_SWAP` spring, the outgoing one playing a child exit (2 px blur + 0.96 text scale) over beUI's 0.16 s ease-out; the cascade is the text cascade's letter roll — letters keyed by position inside a per-value layer, ±105 % of the line on the swap spring under a 3 px blur, `enter_delay(position × 0.025)` with exits at HALF the stagger (beUI's `CASCADE_LETTER_VARIANTS`); the roll adds `El::offset` lanes at 90 % of the line (in from below, out through the top, exit 0.14 s) with the icon roll travelling ±12 pt; the pill shell maps beUI's `VARIANT_CLASS` onto the theme tokens and the `SIZE_CLASS` heights/paddings/gaps, the press squashes to beUI's 0.97 via `press_scale` on the resolved `SPRING_PRESS` (500/30/0.6 → 0.4353 s, bounce 0.155, added to the motion token set), and the width glide — the component's signature read, the pill resizing as the label changes length — rides `El::motion` on beUI's `SPRING_LAYOUT` with an opacity-0 sizer text of the active label keeping the slot wide (beUI's invisible sizer span); the press advances to the next item with cycle wrapping (beUI's `cycle` knob: without it the press stops advancing at the end), the caller owns the value (controlled value + `on_change` with the next index), the icon slot mounts when any item carries an icon, the text slot clips vertically only (beUI's `clipPath: inset(0 -999px)` — clip the line, extend horizontally) so the roll never paints outside the pill; deferred: per-item `ariaLabel` (the label text is the accessible name, as beUI's own fallback) and the ghost variant's `hover:text-foreground` (Rune has no hover-text lane — the hover wash carries the hover) | Ported (validated: compile + headless test) |
| Animated CTA Buttons | the Button section's two CTA variants: the StatefulButton is an idle → loading → success → error state machine where the label swaps with a per-letter cascade (the text cascade's letter roll — letters keyed by position, ±105 % of the line on `SPRING_SWAP` under a 6 px blur, `enter_delay(position × 0.025)`, exits at half the stagger), an icon slot morphs its width 0 ↔ 24 pt with a blur-and-fade so the spinner, check or cross adds/removes its own space smoothly instead of popping the row width, the loading spinner rides `LoopSpec::rotation` (the loader's two-ring construction) and the pill disables while loading — the caller owns the state (beUI's controlled `state` prop verbatim) and the shell resolves its colors from the caller's variant through the button port's `colors`; the MetallicButton is a chrome rim with a traveling reflection — a 9-stop silver `linear_gradient` on a 400 pt strip that drifts 0 % → 13 % → 0 % over 8 s (beUI's idle drift) and a skewed white shimmer strip sweeping 0 % → 310 % across the pill over 0.9 s on hover, both riding `El::live_offset` from a caller-owned `MetallicState` whose `tick` advances the drift phase and the shimmer progress from the poll (the marquee's caller-clock), the strip's width and the hover flag arriving through the marquee's `on_layout_any` / `on_hover_change_any` feedback lanes (part 1b wired them — the first cut left the shared cell un-fed and its drift test was a tautology); the gallery demo arms a poll-owned beat (press Save → the pill disables under a spinner + "Saving…" cascade for 1.4 s → lands on Saved, press again returns to idle — beUI's `setTimeout` beat), with loading/success/error scenes pinning each state; deferred with notes: the base Button's ripple (a per-press expanding circle — needs a per-press canvas layer) and press sound (audio lanes the headless port does not exercise), the MagneticButton's cursor-attracted pull (Rune's hover callbacks give enter/leave but not per-move position), beUI's `size: "icon"` circle, and the ghost variant's `hover:text-foreground` | Ported (validated: compile + headless test) |
| Tilt Card | pointer-driven rotation (verify `El::live_rotation`) | Planned |
| Animated Toast Stack | timed list + `Tx::instant()` entrances | Planned |
| Sortable List | `El::on_drag` reorder | Planned |
| Range Slider | drag + track fill | Planned |
| Arc Picker | `Shape`/canvas drawing + drag | Planned |
| Scroll Animation | `El::on_scroll_offset` + `ScrollPos` | Planned |
| Adaptive Stepper / Expandable Control | state machine + springs | Planned |

## Tier 3 — overlays, anchors, gestures

| Component | Rune mapping | Status |
| --- | --- | --- |
| Tooltip | hover + anchored overlay (playground overlay story) | Planned |
| Popover / Dropdown Menu / Animated Context Menu | anchored popups + focus | Planned |
| Morphing Modal / Center Morph Modal | `El::matched` geometry flight (`examples/matched`) | Planned |
| Drawer / Bottom Sheet | edge-anchored panel + spring + scrim | Planned |
| Image Viewer | overlay + `ImageCache` (`examples/matched` mips scene) | Planned |
| Color Picker / Animated Color Selector | slider/gesture + swatch overlay | Planned |
| Date Range Picker | calendar grid + overlay popover | Planned |
| File Tree | indented keyed list + disclosure springs | Planned |
| Dock / Preview Rail | hover magnification row | Planned |
| Bouncy Sidebar / Animated Sidebar | width spring + overlay | Planned |
| Pull to Refresh | scroll overscroll + spring (mobile-friendly) | Planned |
| Shared Layout Background | `El::matched_in_place` | Planned |
| Bookshelf | virtual 3D-ish shelf — feasibility spike | Planned |

## Tier 4 — custom rendering

| Component | Rune mapping | Status |
| --- | --- | --- |
| Shader Background | `El::effect` + wgpu compute (`examples/gpu-compute`) | Planned |
| QR Code | QR matrix crate + `Shape`/canvas rects | Planned |
| Cylinder Carousel | transforms/perspective spike — needs a feasibility check | Planned |
| Before After Slider | clipped dual images + drag divider | Planned |

## Working rules

- One component per module, one commit per component, snapshot (`--snap`) added
  to the gallery scene in the same commit.
- Every component ships with a `Runtime`-based test (press it, assert the state
  and the animation travel), mirroring `examples/hello`.
- Design tokens: any hex value in `theme.rs` must eventually be matched
  pixel-exact against beUI.dev; until then treat the palette as provisional.
- After each Rune `dev` bump: `cargo build`, `cargo test -p beui`, re-snapshot
  all gallery scenes, and fix diffs before porting anything new.
