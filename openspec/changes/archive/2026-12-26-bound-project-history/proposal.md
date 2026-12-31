## Why

A desktop project retains every undo or redo operation for its entire session. A few large source or nested object replacements can retain more memory than thousands of ordinary edits.

## What Changes

Bound each desktop project's linear history by whole actions and estimated retained bytes across both directions. Guard an oversized edit before publication. Keep revision, savepoint, recovery, playback and identity ownership unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — limit desktop history and require a decision before a non-undoable edit.

## Impact

Portable owned-size estimates for desktop history. No new XML, JS, WASM wire, file or engine contracts.
