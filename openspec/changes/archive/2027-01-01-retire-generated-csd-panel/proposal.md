## Why

Opening a project in read-only mode presents generated code as the main document. The dockable preview duplicates the Project menu dialogs and can be mistaken for an editable CSD.

## What Changes

- Retire the Generated CSD panel, its Window command and background editor updates.
- Keep both explicit screen inspections in the existing modal and retain standalone source editing.
- Default to Project Properties for read-only projects. Ignore retired layout entries while preserving usable panels and diagnostics.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Project CSD inspection, initial layout and older layout restore.

## Impact

Rust desktop, layout compatibility, UI tests and opt-in measurements. No change to project files, startup permissions, command-line defaults or engine execution.
