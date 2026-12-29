## Why

On a dense Score the desktop builds controls for all 2,000 objects during a range edit. Scrolling hides almost all of those controls. A sampled macOS test confirms significant time in their construction.

## What Changes

Limit horizontal work for SoundObject controls while preserving complete Score geometry, input behavior and history. Add deterministic coverage and repeat the opt-in dense workload with optimized binaries.

## Capabilities

### Modified Capabilities

- `desktop-workbench` bounds offscreen object control construction.

## Impact

GPUI timeline and its tests only. No file, engine or playback changes.
