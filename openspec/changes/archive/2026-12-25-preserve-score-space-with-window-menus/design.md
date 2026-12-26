## Context

Phase 195. The in-window menu reduces the available Score height on Linux and Windows. At large zoom levels, editing targets can disappear under a dock boundary.

## Decisions

Account for the actual height of the menu when sizing the toolbar, rails and editor. Trim padding before clipping controls. Preserve the existing Score and piano-roll test viewport sizes and simulate actual clicks on visible regions.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Keep the centered time cards and responsive transport. Use the existing in-window menu on hosts without the macOS menu bar.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
