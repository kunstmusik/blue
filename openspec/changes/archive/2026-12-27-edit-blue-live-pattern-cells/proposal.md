## Why

A Live Space cell can already hold a PatternObject, but composers cannot change its rhythm there. A Score copy loses the Live performance context.

## What Changes

- Open direct Blue Live PatternObjects in the shared Pattern editor. Keep the performance selection independent of editor focus.
- Publish validated grid edits through typed history and expose the same contract through WASM. Change the next preparation without replacing accepted notes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Address direct cell grids by slot and object identity.
- `desktop-workbench` — Open, edit and revisit cells in the existing shared editor.

## Impact

Portable project operations, bindings, desktop inspection and existing parity harnesses. No new XML form, service, execution grant or audio path.
