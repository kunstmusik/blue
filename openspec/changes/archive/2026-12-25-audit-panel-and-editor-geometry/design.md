## Context

Phase 185. Shared controls do not guarantee usable panel composition or intact authored geometry. An empty editor and a populated one can also expose different layout problems.

## Decisions

Compare each panel in two matched sizes. Prioritize lost or clipped controls, draft access and visual hierarchy, keeping deliberate Rust differences explicit. Keep configured size separate from rendered footprint, including child-derived group padding. Apply application zoom once to paint and hit testing. Distinguish route coverage from populated editor and gesture coverage.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Include packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx and the Electron BSBInterfaceCanvas.tsx. Diagnose differences in initial content separately from styling.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
