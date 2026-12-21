## Why

The Effects Library shortcut should reach the shared workspace.

## What Changes

- Route Tools → Effects Library through the existing project library panel with the Effect filter.
- Use the existing activation and focus logic for closed or detached panels.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Effects library command.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
