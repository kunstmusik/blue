## Why

Phase 163 delivered table editing but left the crosshair, marker emphasis and coordinate readout open. A composer needs to see the exact point being adjusted.

## What Changes

Complete transient graph feedback without changing generator or random-stream semantics. Keep explicit numeric Apply and release-only gesture commits.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — The JMask table graph will show the active crosshair, marker and coordinates using the same constrained geometry as the gesture.

## Impact

Phase 204a affects the GPUI desktop workflow. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
