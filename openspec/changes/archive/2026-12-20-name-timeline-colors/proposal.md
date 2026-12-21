## Why

Timeline color literals can drift independently despite shared presentation roles.

## What Changes

- Name fixed timeline colors by role without changing displayed values.
- Preserve authored colors, selection alpha and timing rows. Compare matched Score frames.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Stable timeline presentation roles.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
