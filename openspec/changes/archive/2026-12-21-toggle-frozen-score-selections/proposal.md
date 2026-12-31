## Why

Authors need one undo step when freezing several objects or restoring a mixture of sources and rendered objects.

## What Changes

- Apply one reversible operation for a selection of distinct eligible placements using the same document, revision and history state.
- Verify rejection of invalid items, exact source restoration, order, undo, redo and persistence.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Atomic score selection freeze and restoration.

## Impact

Keep the existing supported rendering contexts and private source storage. Check all targets before publishing changes and keep each placement identity.
