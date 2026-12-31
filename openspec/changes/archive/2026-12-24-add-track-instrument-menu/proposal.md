## Why

The instrument button of a Track offers only Paste. Electron also creates, edits, cuts and copies the Track's instrument there. The project owner asked for this on 2026-12-23.

## What Changes

- Add Edit Instrument, Use New Instrument, Cut and Copy to the menu of the Track instrument button.
- Edit a Track's instrument with the editors that the Orchestra uses.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `project-editing`: Instruments owned by a Track.
- `desktop-workbench`: Menu and editor of a Track instrument.

## Impact

- `rust/crates/blue-data/src/project/{score,instrument}` and their tests
- `apps/blue-gpui/src/workbench/{timeline/layer_controls,orchestra}`
- No XML format, dependency or C++ change
