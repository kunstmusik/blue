## Why

Phase 252a gives composers a way to see where a placement or tempo point will land. The Score currently draws axis ticks regardless of the chosen subdivisions. In 7/8 these can miss both the bar boundary and the next automatic subdivision.

## What Changes

- Draw visible snap guides behind ordinary SoundObject rows and the tempo curve using the existing project snap settings and local Score scale. Keep guide positions stable while scrolling and bound the work for dense grids.
- Correct creation, paste and Clips drop positions when the pointer is exactly on a projected guide. Preserve floor snapping between guides, the portable gesture contract, ruler labels, Track and Pattern row backgrounds and editor-local grids. Keep other selection, conversion and transfer work independent.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Display snap guides for Score objects and tempo points.

## Impact

The GPUI timeline and its read-only timing inputs change. This adds no persisted setting, command, permission, engine request or new WASM operation. The existing Score snap controls remain the only settings for these guides.
