## Context

Phase 190. Composers need to copy engine text for diagnostics and clear the displayed log between runs.

## Decisions

Keep the engine transcript with the Player. Treat clearing as a local view action, and leave project diagnostics and history intact. Use focus-scoped clipboard commands with visible, named controls.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Compare packages/blue-app/src/renderer/components/workbench/panels/output/OutputPanel.tsx with the initial Rust status and the populated log.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
