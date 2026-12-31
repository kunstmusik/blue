## Why

Machine UDOs need placement-local access with independent project scope.

## What Changes

- Allow editing the private opcode collection of an editable Machine through typed history and the UDO tab.
- Check lock state, validation, project scope, isolation, canonical reload and undo.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Private Machine opcode authoring.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
