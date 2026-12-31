# Phase 31 piano roll clipboard

## Why

Composers can edit groups but cannot reuse a phrase at a new beat or pitch. Finish the note editing commands on directly placed piano rolls before starting roll properties and fields.

## What Changes

Add focused copy, cut and paste commands, Ctrl or Cmd plus a click in empty space, and the Electron note context menu. Use an independent in-memory note clipboard, preserve ordered note data and make each changed cut or paste one history entry. Protect text editors, the score clipboard and other projects. Keep OS clipboard interchange, field editing, note audition and other object editors separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` gains reversible batch insertion with complete note payloads and a detached native copy operation.
- `desktop-workbench` gains local note clipboard commands and the grid menu.

## Impact

Extend the portable Rust patch, existing WASM and JS adapter, native editor and differential tests. No XML schema, dependency or packaging changes. Use original code within the existing GPL scope and internal Electron behavior for reference. Preserve data notices.
