## Why

Score authors need to navigate markers, keep notes and inspect the current undo branch without leaving their project.

## What Changes

- Open Markers, Scratch Pad and Undo History on demand in the properties dock and route commands to the owning project.
- Edit marker labels, position and time base through history. Support navigation and removal.
- Edit project Scratch Pad text and Word Wrap through history. Preserve pending edits across panel changes and save.
- Show newest history entries first with the current position, saved state and project Undo and Redo commands.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Project utility panels.

## Impact

Keep portable marker and scratch edits in the document model with native and WASM coverage. Derive history rows and controls from the owning session and reuse existing undo/redo coordination. Avoid persisting runtime history into project XML.
