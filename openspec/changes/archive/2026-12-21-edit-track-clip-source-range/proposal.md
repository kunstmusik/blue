## Why

An author needs to see and change which part of a recording plays.

## What Changes

- Expose reversible source-range changes for Score Track clips and local waveform magnification.
- Test forward, reverse and legacy sources, rejected bounds, local navigation and selection changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — AudioClip source boundaries and waveform inspection.

## Impact

Keep viewing state per editor. Validate persisted metadata, bounds and fades before swapping a clip. Use the existing preview path and document waveform resolution limits.
