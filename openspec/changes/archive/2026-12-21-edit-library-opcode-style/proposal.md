## Why

Standalone opcode editing needs the same style changes as the Electron library editor.

## What Changes

- Allow conversion between Classic and Modern syntax in the library draft and derive recursive completion from that draft alone.
- Exercise invalid signatures, changed draft text, save, reopen, revert, stale replies and independence from the open project.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Standalone library opcode conversion.

## Impact

Reuse the conservative converter in blue-data and the existing detached draft. No helper operation or schema changes.
