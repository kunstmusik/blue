## Why

Script editors currently report the missing runtime even for controlled JavaScript projects.

## What Changes

- Test only the selected JavaScript placement and its initialization in a fresh granted session.
- Use the current draft without committing it and discard cancelled or stale results.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — JavaScript score test.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
