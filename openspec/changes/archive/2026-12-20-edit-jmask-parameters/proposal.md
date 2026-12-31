## Why

The existing operation covers only two generator types.

## What Changes

- Edit typed JMask generators and modifiers as one validated history operation.
- Verify undo, redo, savepoint behavior and rejection without consuming redo.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Typed JMask controls.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
