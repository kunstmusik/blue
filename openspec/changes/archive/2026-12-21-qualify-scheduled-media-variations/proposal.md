## Why

The prepared Track path is qualified at constant tempo. Variable-tempo fallback and overlapping Original-speed readers need measured audio evidence.

## What Changes

- Verify stepped and ramped tempo with overlapping Original clips in Rust and Electron.
- Exercise cancellation between reader preparations and preserve the fixed-tempo stretch boundary.

## Capabilities

### Modified Capabilities

- `host-execution`: Evidence for preparing and rendering Track media across playback profiles.

## Impact

Host and model regression tests and an opt-in desktop reference comparison.
