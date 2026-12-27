## Why

The disk status dialog shows one render clock during Freeze. After one item renders, that clock remains visible during preparation of the next. A composer cannot tell which object is running, which work would be lost on Cancel or whether a staged file has been committed.

## What Changes

- Show ordered Freeze and Unfreeze actions and per-item status in the existing dialog with one active item and one batch Cancel action.
- Reset progress at item boundaries. Distinguish staged work from successful publication, failure and cancellation.
- Verify cancellation after partial staging, while a worker is still active and at the publication boundary.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` reports sequential Freeze progress for the pinned selection.

## Impact

GPUI Freeze and offline presentation only. Retain the single history operation, synchronous restore-only path, existing media grants, validated PCM16 output, supported objects and no-clobber publication. No model, engine, XML or WASM changes.
