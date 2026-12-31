## Context

Phase 186. Temporary capture scripts can select a stale executable or lose evidence of which panel was active. A route count alone cannot prove layout or accessibility.

## Decisions

Gate a native offscreen capture path behind a test-only build feature, with explicit output, an isolated fixture and settings, and no automatic baseline update. Verify active routes and dimensions. Use the current Blue executable. Keep focused keyboard, geometry and accessible name assertions in ordinary tests. Document review of differences before accepting new images.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Use the same dimensions and fixture. Keep observations about macOS physical windows separate from offscreen pixels.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
