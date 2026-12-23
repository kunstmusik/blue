## Why

Composers cannot edit the choices of a dropdown or the lines of a Line Object in the GPUI BSB Designer, so building an instrument interface still needs Electron. Editing a BlueX7 voice during playback stops the performance, although Electron sends the change to the running engine. Whether automated BlueSynthBuilder parameters survive a trip through the library has never been verified.

## What Changes

- Add Electron's Dropdown Items and Lines editors to the BSB property sheet, for instruments, Machines, effects and detached library definitions.
- Send BlueX7 voice edits, envelope edits, resets and voice imports to compatible ordinary and powered performances.
- Verify, and correct if needed, that automated parameters keep their curves and enabled state when an instrument is copied to a library and inserted again.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `project-editing`: Typed dropdown item and line definition edits, and automation in instrument transfers.
- `desktop-workbench`: The two property sheet editors and live BlueX7 feedback.
- `host-execution`: Delivery of BlueX7 values to a running performance.

## Impact

- `rust/crates/blue-data/src/project/bsb/{controls,design,editing}.rs`, `bsb/widget/{choices,lines}.rs`, `operation/live.rs`, `engine_plan.rs` and tests
- `rust/crates/blue-data-wasm` and `rust/parity` for the new typed edits
- `apps/blue-gpui/src/workbench/bsb/designer/sheet*` and tests
- No new dependency, XML format, wire format or C++ change
- The XY Controller needs no work. Electron offers only the property fields that GPUI already has. Showing the engine's current automated values in the BlueX7 editor stays open.
