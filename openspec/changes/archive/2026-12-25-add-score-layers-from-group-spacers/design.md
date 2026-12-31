## Context

Phase 197. Adding a layer from the Score should not require opening Score Manager. Note processor targets also need to be discoverable.

## Decisions

Use a matching spacer on both scroll panes. Dispatch an existing typed layer command after checking the captured target. Keep note processor activation separate from layer creation. Leave unavailable nested operations explicit.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Reference the ScorePanel, ScoreToolbar and layer group headers under packages/blue-app/src/renderer/components/workbench/panels/score. Use the owner's simplified Score controls in Rust.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
