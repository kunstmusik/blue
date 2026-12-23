## Why

Electron offers Open Manual for the opcode at the caret and an Opcodes insertion menu in its Csound editor. GPUI has neither, because the Rust application has no catalog of Csound opcodes. The work was split from `expand-repl-bindings-and-csound-tools`.

## What Changes

- Add a catalog of built-in opcode names, categories and manual page names.
- Add Open Manual for the opcode at the caret.
- Add the Opcodes insertion menu, which inserts the opcode name.

This change waits for the project owner to approve the catalog's source and terms.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Editor menu entries.

## Impact

- One data file, `apps/blue-gpui/src/{workbench/code_repository,about}`, third-party notices and packaging checks
- No C++, XML or runtime dependency change
