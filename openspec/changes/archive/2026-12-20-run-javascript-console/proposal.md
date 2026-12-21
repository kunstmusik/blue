## Why

The registered JavaScript console lacks an interpreter.

## What Changes

- Evaluate one command at a time in an isolated project console and support reset.
- Drop state on loss of grant and ignore late responses without affecting compilation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Project JavaScript console.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
