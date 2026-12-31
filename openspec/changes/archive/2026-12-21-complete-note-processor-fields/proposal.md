## Why

Chain editing needs a check against each Electron family and its retained data.

## What Changes

- Make processor parameter and preset workflows available for every supported family, with a focused code editor for Python and visible tuning details.
- Exercise preset import and save, cancellation, undo, invalid fields, reopening and protected drafts.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Complete Note Processor parameters and presets.
- `project-editing` — Detached preset publication and typed processor operations.
- `project-xml` — RandomAdd, RandomMultiply, LineAdd, LineMultiply and TimeWarp.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
