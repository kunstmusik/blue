## Why

A composer can already transfer a nested BlueSynthBuilder instrument to Orchestra and change its private opcode there. They cannot correct the original opcode body in the user library. Editing a pasted copy leaves future copies unchanged.

## What Changes

- Expose existing embedded user-defined opcodes (UDOs) in a saved user-library BlueSynthBuilder. Allow edits to body and comments alongside existing instrument fields. Preserve declaration style, signature, names, ordering and all bindings.
- Keep these drafts detached. Save the whole item once against its original revision. Verify the saved sound through an explicit independent transfer and generated CSD.
- Leave list mutations, signature changes, conversion, effect and Machine owners, drag into the list, interface design and executing Test to separate changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers preparation of validated detached resource replacements.
- `desktop-workbench` covers private UDO selection, detached drafts and guarded library publication.

## Impact

Portable Rust resource editing, GPUI Library Item Editor, existing native library service consumers and parity fixtures. No project format, SQLite schema, engine, permission, release or packaging change.
