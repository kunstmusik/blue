## Why

The automatic generated tab does not provide the explicit disk inspection command.

## What Changes

- Display the requested disk or realtime CSD in a read-only dialog from the current project.
- Bind Cmd/Ctrl+Shift+G for disk. Preserve unaccepted drafts, handle errors and cancellation without publishing stale output.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Profile-specific CSD inspection.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
