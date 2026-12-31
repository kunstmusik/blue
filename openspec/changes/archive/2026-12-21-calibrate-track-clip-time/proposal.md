## Why

A legacy clip cannot be calibrated by the existing bounded-only speed command.

## What Changes

- Allow direct BPM, beats and Original seconds entry on eligible Score Track recordings through typed document operations.
- Verify cancellation, stale drafts, calibration on legacy projects, timing, undo, XML and generation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — AudioClip calibration and duration entry.

## Impact

Use authored timing as the source of truth. Respect mode semantics, reverse playback and fades. Keep scheduling and tempo ramps separate.
