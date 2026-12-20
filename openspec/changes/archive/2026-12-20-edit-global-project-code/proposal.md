## Why

Global code and tables are preserved by the compiler but lack the project editors used in Electron. Editing an instrument’s globals cannot replace project-wide authoring.

## What Changes

Expose project Tables, Global Orchestra and Global Score as three independently addressable workspace editors, through the Window menu and Cmd/Ctrl+4, 5 and 6. Preserve authored content, undo and projections. Handle Project Properties in a separate change. Track live code evaluation separately from text edits.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers Project code fields.
- `desktop-workbench` covers Project code panes.

## Impact

Portable project editing, desktop project sessions, GPUI and differential coverage. Keep existing file formats and host boundaries.
