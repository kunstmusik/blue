## Why

Tracker has a grid but lacks the track column editor.

## What Changes

- Provide track column creation, selection, configuration, ordering and deletion with validated history edits.
- Verify cancellation, track rows, generated score, undo, redo and canonical reopen.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Tracker track and column authoring.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
