## Why

Orchestra currently shows a read-only block of embedded source. A composer needs to edit a local UDO without changing same-name definitions in another instrument or the project.

## What Changes

- Add typed definition and list edits for GenericInstrument and BlueSynthBuilder assignments.
- Reuse the project UDO workspace in Orchestra and protect drafts across assignment changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers instrument-local UDO authoring.
- `desktop-workbench` covers embedded Orchestra opcode workspace.

## Impact

Rust data, WASM, JS, native parity, Orchestra and Workbench. Keep existing file formats, alias resolution and host execution policy.
