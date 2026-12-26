## Why

The lower Track waveform already supports frame-rounded In and Out drags, fade handles and slip. Its source boundaries lack keyboard nudges. Electron uses time steps, which do not identify an individual source frame.

## What Changes

Focus each source edge, provide the Electron time steps and add an explicit exact-frame modifier. Preserve drag, slip and fade ownership.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Keyboard movement of source edges.

## Impact

Phase 209a affects waveform boundary keys. Keep existing project formats, permissions and dependencies. Fade keyboard controls, additional waveform detail and stretch scheduling stay separate.
