# Phase 69 — Point and single-line editing

## Why

Once a composer can see an assigned parameter, they need to shape its curve and audition the resulting score. Phase 69 brings the Single Line gestures to GPUI and exposes the corresponding native and WASM point edits.

## What Changes

- Add press-and-drag insertion, point movement and deletion, and a single-line range with horizontal move and scale and vertical value adjustment.
- Validate ordered points, bounds, precision and grid timing before publication. Preserve equal-time transitions and existing curve metadata.
- Commit one reversible edit per completed gesture. Use committed output on explicit replay and render. Phase 73 owns in-run reconciliation.

## Capabilities

### Modified Capabilities

- `project-editing` — Add revision-bound point and single-line range operations with reversible publication.
- `desktop-workbench` — Add focused Single Line gestures and cancellation.

## Impact

Portable Rust curve editing, WASM and JS, and GPUI Timeline are affected. Current and historical .blue forms remain governed by the existing XML contract. The plan calls for original code within the affected components, with Electron and Java as behavioral references. No new dependencies or packaged assets are planned.
