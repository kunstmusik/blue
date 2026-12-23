## Why

Machine knobs and Machine automation are only heard on the next Play. The project owner wants Machines to behave like every other instrument: a knob is heard while it turns, removed automation frees its knob at once and nothing stops playback. The Sound Automation editor also shows one line at a time and has no playback cursor, unlike Electron.

## What Changes

- Turning a Machine control, recalling a preset, undo and redo are heard during ordinary Play, including on a held note.
- Adding, editing or removing Machine automation is heard during playback.
- The Sound Automation editor draws the other enabled lines behind the selected one and shows a moving playback cursor.
- A Machine with Score and Audio output (Both) compiles when it has controls, as in Electron.

Apply to Audio needs Machines on shared in-engine sessions, which GPUI does not have. It is specified separately in `add-machine-apply-to-audio`.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Live Machine controls and automation, background lines and cursor in Sound Automation.
- `csd-generation`: Ownership metadata of private Machine channels and Machines with Both output.

## Impact

- `rust/crates/blue-data/src/project/{score/render,engine_plan,operation/live}*` and tests
- `apps/blue-gpui/src/engine/live*`, `apps/blue-gpui/src/workbench/sound_object_editor/machine/automation*`
- No C++, XML, dependency or disk CSD change.
