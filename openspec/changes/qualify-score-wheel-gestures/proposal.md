## Why

Electron writes zoomIterations. Treating every modified wheel event as Score zoom risks changing layer heights or saved data.

## What Changes

Compare apps/blue-gpui/src/workbench/timeline.rs score_wheel and zoom_at with Electron and document the persistence decision.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Score gesture routing and persistence decision.

## Impact

Phase 213 qualifies existing behavior for composers and maintainers. Preserve project formats, host permissions and release defaults. Record uncovered defects for focused fixes.
