## Why

A composer editing a GenericScore in the user library needs to check the notes produced by the current text and duration before saving the item or placing it in a project.

## What Changes

- Add Test and Cancel Test to the editable GenericScore source in the Library Item Editor.
- Validate the pending fields and generate score text in an isolated in-memory project at beat zero. Present the result or diagnostic in the existing score preview.
- Discard obsolete results and preserve library drafts, stored items, project history and active playback.

Phase 254f covers generated score text only. Support Cmd/Ctrl+T in the focused library source. Audition, runtime-backed objects and other editors remain separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers detached GenericScore Test, cancellation and result ownership.

## Impact

The GPUI library editor reuses portable resource validation, Score insertion and Test. There is no change to the XML or SQLite format, project commands, execution permissions, engine or runtime dependencies.
