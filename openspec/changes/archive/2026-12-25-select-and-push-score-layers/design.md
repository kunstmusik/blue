## Context

Phase 198. The manager can move single layers but composers need direct selection, keyboard navigation and ordered reordering from the Score.

## Decisions

Use header focus independent of objects and text editors. Plain selection anchors one row. Shift extends a range and Alt+Up or Alt+Down moves it. Move the adjacent outside row across the range using one typed history operation. Reject stale, unsupported and cross-group moves. Keep nested structural operations separate.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Reference the ScorePanel, ScoreToolbar and layer group headers under packages/blue-app/src/renderer/components/workbench/panels/score. Use the owner's simplified Score controls in Rust.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
