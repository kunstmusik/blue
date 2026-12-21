## Why

Edit script source and the retained Process on Load flag directly from a score placement. Respect the existing separation between editing and execution.

## What Changes

- Add PythonObject and JavaScriptObject creation and expose all three script editors on selection.
- Preserve source and flags across undo, redo and XML reload, checking native and WASM patches.
- Exercise draft cancellation, save, stale target handling and the existing execution boundary.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Scripted score object editors.

## Impact

Keep source and flag in one typed edit. Editing or opening an object must never grant execution permissions or start a process. Use existing runtime policies for supported generation. Track interactive reinitialization and unavailable runtimes separately.
