## Context

Phase 187. A keyboard user must be able to reach and confirm a specific voice in a long SysEx bank without changing the wrong instrument.

## Decisions

Keep per-slot focus handles for the lifetime of the modal. Use arrows and Home/End as additional Rust shortcuts, let the focused button own confirmation, preserve Escape and revalidate the original project and editor before publishing.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. The bank in packages/blue-app/src/renderer/components/instruments/blue-x7/sysex-import-dialog.tsx uses native buttons in a scrollable grid. Compare the corresponding chooser separately from an empty Orchestra panel.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
