## Context

Phase 182. Numeric sizes across GPUI have drifted from the approved font metrics. The Machine ruler uses 10 and several major titles use 16 or 18.

## Decisions

Apply role metrics to Styled elements in rems. Keep semantic emphasis and deliberate compact line boxes, and handle code, authored previews, icons and data-dependent drawings separately. Validate representative metrics and fail the desktop test suite on new unreviewed assignments. Keep diagnostics specific to the offending source.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Electron declares Body 13/16, Callout 12/15, dense Subheadline 11/14 and major Title 2 at 17/22.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
