## Context

Phase 184. An automatically targeted phrase opens a bottom editor immediately and reduces the visible Score by about 210 logical pixels. Transport alignment also differs when its leading controls take more room than its trailing controls.

## Decisions

Keep the draft target independent of layout. Resolve new or reset defaults separately from restored layouts and explicit panel actions. A user selecting a phrase can reveal the editor normally. Keep pinned ruler and lane alignment and scale paint and hit geometry together. Let the central cards stay centered while reserving natural leading control widths and wrapping on constrained screens.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. See packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx. At 1200 the observed readout group center was near x624 and the first layer began near y211.5, compared with x600 and y207 in GPUI. At 900 the readout already wraps. Mixer and Output occupy the minimized bottom rail after Reset Windows.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
