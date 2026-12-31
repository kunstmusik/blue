## Why

Each Test after editing a user GenericScore can start another background generator even while earlier cancelled requests still run. Publication guards prevent stale dialogs but do not limit work.

## What Changes

- Serialize generation in each Library Item Editor. Keep one latest explicit Test while a cancelled generator finishes.
- Drop invalidated waiting requests before starting them. Preserve the existing Test shortcut, cancellation, focus and result rules.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Bound background work for detached library score tests.

## Impact

GPUI Library Item Editor and headless tests only. No changes to the portable generator, library database, audio, project history or persisted data.
