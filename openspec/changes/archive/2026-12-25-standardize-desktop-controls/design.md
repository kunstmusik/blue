## Context

Phase 183. Kit component defaults override the enclosing typography and leave inconsistent keyboard focus, button states and tab selection.

## Decisions

Set named theme states and use a nested text element for Kit buttons that impose their own label size. Preserve the action’s accessible name. Refine the input itself, retain IME and input ownership, and leave editor and BSB preview fonts alone. Reuse the bounded popup policy and splitter pointer geometry. Keep native menu handling, keyboard behavior and Kit fullscreen. If Kit fixes a tab or row metric without a public setter, record the variance and verify the control remains reachable.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Compare the dark Project Properties inputs, Score tab active edge, Mixer strips and menu chrome against packages/blue-app/src/renderer/styles/index.css. The toolbar uses 36-unit buttons and panel tabs have a three-unit active stripe.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
