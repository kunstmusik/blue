# Author BlueSynthBuilder interfaces in project history

## Why

The performance surface can change a value but cannot create a new control, change its stored geometry or adjust the grid. The desktop and WASM clients need one reversible design contract.

## What Changes

- Extend the portable BSB model in `project/bsb` with typed grid, nested creation, position, removal, stored dimensions and property edits. Protect identities, bindings, presets and automation.
- Integrate design edits into the arrangement history and expose detached grid state. Check commit, undo, redo, clean state, invalid input, no-op and canonical reopen.
- Extend `rust/js` and the differential tests with authorable wire commands and compare saved XML and generated CSD against the live model in native and WASM checks.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds BlueSynthBuilder interface authoring.

## Impact

Portable project editing and the JS wrapper. Follow with desktop selection and drag, multi-selection and preset management.
