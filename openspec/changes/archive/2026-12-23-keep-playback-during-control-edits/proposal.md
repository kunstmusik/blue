## Why

Turning a control can stop playback in GPUI. It happens when the control's automation was just removed, when the value is compiled into the instrument text, when too many values change at once and when the engine declines a write. A composer adjusting a sound should never lose the performance. The project owner requires that controls keep playing in every case and that a control works as soon as its automation is removed.

## What Changes

- Removing or disabling automation during playback stops the curve and hands the control back immediately. Enabling, assigning, undoing and redoing apply the same way.
- Editing a control never stops playback. A value that the running pass cannot take is kept in the project and a notice says it is heard on the next Play.
- Effect bypass and Send on/off are heard at once, including owners that were off when Play started. Mixer, panning, instrument and non-audio layer toggles never stop playback.
- A write that the engine declines keeps the last sounding value and playback continues.
- Repeated edits of a BlueX7 control on one held note are all heard. The shared BlueX7 orchestra restored the original values after one control block. The fix also applies to Electron.
- **BREAKING** for the previous rule that an edit without a verified live path stops playback: that rule no longer covers control edits. It still covers structural edits such as instrument code, widget layout and score changes.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `project-editing`: The rule for stopping playback on commit, undo and redo.
- `desktop-workbench`: Live control and automation behavior and its notices.
- `host-execution`: Creating and deleting automation definitions on a running ordinary pass.

## Impact

- `rust/crates/blue-data/src/project/operation/live.rs`, `engine_plan/live.rs`, `engine_plan/live/automation.rs`, the interactive playback generator under `csd/` and tests
- `rust/crates/blue-host/src/engine/{protocol,unix/automation}.rs` and tests
- `apps/blue-gpui/src/engine/live*`, the playback workers and their notices
- `packages/blue-data/resources/blue-x7-modern/bluex7.orc`, its generated module, provenance record, render tests and fixture, and the identical Rust copy
- No C++ change. Blue Engine already implements creation and deletion of automation, which Electron uses. No new dependency or XML change.
