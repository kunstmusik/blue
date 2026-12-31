# Manage BlueSynthBuilder instrument presets

## Why

The performance bar can recall a preset. Authors also need to capture their own settings, organize folders and keep existing values in sync as the interface evolves.

## What Changes

- Support typed preset and folder creation, update, synchronization, rename, move, copy and removal. Preserve preset IDs, selection and modified state across XML, undo and redo.
- Expose the preset tree to desktop and WASM. Test nested and same-name folders, invalid destinations and atomic rejection.
- Add the preset bar actions and manager with typed dispatch and explicit acceptance for destructive edits. Keep deferred actions bound to the project, revision and frame.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds BlueSynthBuilder preset authoring.
- `desktop-workbench` adds Instrument preset manager.

## Impact

Portable preset and widget operations, JS and WASM wire contracts and the desktop interface. No engine protocol changes.
