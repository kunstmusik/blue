## Why

The project owner asked that nothing the user edits stops playback. Controls, Mixer edits, instruments and tool edits already keep a pass playing. Every other edit still stops it, for example moving a note, editing a score object or changing the layout of a BlueSynthBuilder instrument. Electron keeps playing during all of them.

## What Changes

- Keep playing after every edit, undo and redo. What the pass cannot take is saved and heard at the next Play, with the existing notice.
- Keep a Play that is still being prepared when the project is edited.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `project-editing`: No edit stops playback.
- `desktop-workbench`: The notice, and edits while Play is being prepared.

## Impact

- `apps/blue-gpui/src/{engine,history,project,workbench}`
- `rust/crates/blue-data/src/project/operation/live.rs`
- No XML format, dependency or C++ change
