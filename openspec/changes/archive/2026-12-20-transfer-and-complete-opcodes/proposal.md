## Why

Authors need to exchange definitions with existing Blue files and Csound projects and see the right overloaded signatures while writing code.

## What Changes

- Add lossless Blue UDO exchange and guarded Csound declaration import and export. Insert one or more definitions atomically and give each copy a fresh key.
- Add UDO clipboard commands and editor completion for visible local and project signatures.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers portable UDO exchange.
- `desktop-workbench` covers UDO transfers and completion.

## Impact

Portable opcode list edits, resource parsing, WASM/JS, workbench UDOs and Csound editors. Phase 85 connects user library destinations to the same transfer path.
