## Why

Composers can edit an existing BlueSynthBuilder but still need a way to start one or reuse an existing GenericInstrument.

## What Changes

Add BlueSynthBuilder to the Orchestra creation menu and convert a selected GenericInstrument in place. Keep replacement, disk transfer, BlueX7 and script editing separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers Reversible BlueSynthBuilder creation and conversion.
- `desktop-workbench` covers Orchestra BlueSynthBuilder authoring commands.

## Impact

Portable project editing, desktop project sessions, GPUI and differential coverage. Keep existing file formats and host boundaries.
