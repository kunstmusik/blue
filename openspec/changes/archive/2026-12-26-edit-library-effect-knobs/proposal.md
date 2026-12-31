## Why

A composer who wants a quieter default gain for future Mixer inserts can already change the code of a user library effect. They need a way to turn its existing knob and save the new setting without changing any copy already in use.

## What Changes

- Extend the Library Item Editor's existing Interface and local knob history to saved user effects with authored controls.
- Validate manual bindings and combine knob values, supported parent fields and existing private opcode edits in one revision-checked library save.
- Verify independent copies before and after a save with project undo, reload, generated CSD and a controlled offline gain measurement.

Phase 254d2 leaves the designer, additional widget editing, port and declaration list changes, drag and drop, Preview, Test and live Mixer updates outside this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers effect Interface visibility, local edits, parking and publication.
- `project-editing` covers validated effect knob preparation and independent Mixer transfers.

## Impact

Changes touch Rust resource editing, the shared effect control projection and GPUI library drafts. Existing native SQLite storage, Mixer operations and offline engine checks supply verification. No new XML format, SQLite schema, JS contract, permissions or deployment requirements.
