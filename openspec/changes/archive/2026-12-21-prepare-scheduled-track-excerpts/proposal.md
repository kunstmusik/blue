## Why

A single raw reader cannot describe overlapping or calibrated recordings.

## What Changes

- Prepare bounded, independently keyed Score Track events and reuse qualified constant-tempo stretch recipes through the existing portable model.
- Compare Sync and Re-Pitch and document Electron's variable tempo limits, ordinary playback fallback and mid-excerpt constraints.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Scheduled Track playback recipes.

## Impact

Match packages/blue-data/src/score/runtime-score.ts, track-audio-playback.ts and the Electron shared playback preparer. Reuse existing source authorization. A portable recipe is data, never executable authority. Use named WASM responses bound to document, revision and authored paths.
