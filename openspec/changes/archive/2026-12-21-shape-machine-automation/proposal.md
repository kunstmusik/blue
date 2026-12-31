## Why

Numeric text alone does not offer the direct envelope manipulation in Electron.

## What Changes

- Support placement-local point gestures and retain the correct phase and parameter throughout each gesture.
- Verify cancellation, stale selection, curve constraints, playback output and a single undo per commit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Machine automation point gestures.
- `csd-generation` — Private Machine automation for Project Audio.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
