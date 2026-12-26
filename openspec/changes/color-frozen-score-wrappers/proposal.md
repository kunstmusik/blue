## Why

Phase 199a rejects an entire color command when a differing Frozen wrapper fails the general properties check. Electron permits the wrapper color to change.

## What Changes

Allow only the outer Frozen color in the existing Apply Layer Color to All Clips command. Keep Instance handling and frozen audio ownership unchanged.

## Capabilities

### Modified Capabilities

- `project-editing` — The layer color action will include the outer Frozen color without modifying the saved original or audio asset.

## Impact

Phase 202b affects the shared native and WASM implementation and its desktop consumers. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
