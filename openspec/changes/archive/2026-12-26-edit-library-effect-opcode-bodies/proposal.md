## Why

A composer can edit a user effect's main code and comments or change the private opcode in a Mixer copy. Neither route lets them correct an existing private user-defined opcode (UDO) in the original library effect for future copies.

## What Changes

- Open a stored effect from Libraries and expose its existing UDOs in the Library Item Editor. Let the composer edit individual bodies and comments with local text undo and effect-scoped completion.
- Save private edits and supported parent fields together against the loaded item revision. Keep ports, declarations, bindings and earlier Mixer instances intact unless the composer explicitly edits a supported parent field.
- Verify independent pre- and post-fader copies through typed Mixer operations, project undo and redo, XML reload and generated CSD.

Phase 254d1 excludes effect knob editing, declaration and list mutations, drag and drop, Preview, Test and measured audio. Track those separately.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers the library effect UDO view, local drafts and guarded publication.
- `project-editing` covers detached effect preparation and the independence of copies made across a library edit.

## Impact

Portable Rust resource editing and GPUI Library Item Editor. Reuse native Unified Libraries and existing project transfer operations. No XML format, SQLite schema, JS wire contract, engine, permissions, packaging or release change.
