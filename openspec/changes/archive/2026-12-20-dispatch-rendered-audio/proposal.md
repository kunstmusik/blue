## Why

Users need to hear or locate a completed disk render directly.

## What Changes

- Offer Render to Disk and Play and Render to Disk and Open beside Render to Disk.
- Use the existing Audio File Player and Electron’s reveal fallback without external command execution.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Render completion actions.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
