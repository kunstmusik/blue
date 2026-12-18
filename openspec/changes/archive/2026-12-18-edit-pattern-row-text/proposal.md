# Edit pattern row names and scores

## Why

Composers can change a rhythm but still need to leave the workbench to name a row or change the notes it plays.

## What Changes

- Make the selected row's name and multiline Csound text editable in the bottom editor. Keep text drafts bound to one row and project revision.
- Support cancellation, save, undo and redo. Preserve whitespace and invalidate generated output and playback only when a change is accepted.

## Capabilities

### Modified Capabilities

- `project-editing` — Add typed reversible row text operations, native and WASM tests, and an Electron data model comparison.
- `desktop-workbench` — Make the existing pattern score preview editable with Electron layout and integrated draft settlement.

## Impact

Affects the document, pattern editor, JS type declarations, parity exercises and workbench commands. Existing XML, licenses and runtime permissions remain unchanged.
