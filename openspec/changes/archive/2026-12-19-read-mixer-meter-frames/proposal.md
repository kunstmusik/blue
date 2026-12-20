# Phase 64 — Run-scoped engine meter readback

## Why

GPUI launches a one-shot Csound process whose progress messages contain elapsed time. Strip meters need bounded measurements from that same performance.

## What Changes

- Add an opt-in path from Phase 63 playback bindings to real meter samples for the owning Player.
- Demonstrate correct attribution, failure isolation and teardown across loops, cancellation and restart before exposing the display.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers host-owned consumption of measured frames for one playback run.

## Impact

Covers the GPUI playback host and the existing native blue-engine integration. Preserve unmetered playback, progress, diagnostics and Electron protocol compatibility. No visible controls or live parameter writes. Use original work in the existing license scopes. No new dependencies or assets are planned.
