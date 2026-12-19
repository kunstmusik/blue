# Phase 29 — Create and remove piano roll notes

## Why

Composers can move and resize existing notes but cannot enter a new phrase or remove a wrong note. Once the note count changes, selection by array index alone can silently target a different note.

## What Changes

- Shift-click or Shift-drag in empty piano roll space to append a note. Remove a selected note with Backspace or Delete in the focused grid.
- Preserve the identities of surviving notes and restore the complete removed event on undo.
- Keep group gestures, the context menu and clipboard together for a follow-up. Defer audition, automatic scrolling, fields and settings.

## Capabilities

### Modified Capabilities

- `project-editing` — Reversible structural note operations with runtime identity.
- `desktop-workbench` — Preview, commit and cancel note entry and route focused deletion.
- `project-xml` — Check discrete field values after conversion so a saved note stays reloadable.

## Impact

Extend the current Rust operation, JS declarations, WASM and native consumers and GPUI editor. Use Electron and the MIT data package as behavioral references. Reject converted discrete field values that would prevent reopening the project. The XML shape, shipped examples, locked dependencies and host access remain unchanged.
