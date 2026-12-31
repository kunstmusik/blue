## Why

A composer can change a nested knob after inserting a BlueSynthBuilder into Orchestra. To make the next copy start at a different frequency, they need to edit the saved user instrument itself while the existing arrangement keeps its sound.

## What Changes

- Display the detached instrument interface and allow one manually bound knob value change per gesture, including inside nested groups. Keep other control families read-only.
- Give knob edits item-local undo, redo and cancellation. Save them with pending metadata and private opcode edits in one guarded library update.
- Prove independent transfers before and after saving. Preserve the existing project, playback, automation, presets and library identities.
- Defer unbound controls, banks, XY, choice, line, text and file controls, preset editing, designer operations, effects and Test. Opening a stored path grants no access.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers the nested instrument Interface, focus and detached gestures.

- `project-editing` covers typed detached knob preparation, local history, publication and independent transfers.

## Impact

Portable Rust resource editing, GPUI Library Item Editor and native library interoperability tests. No project format, SQLite schema, engine, permissions, production JS, packaging or release changes.
