# Phase 28 — Resize a note in a placed piano roll

## Why

A composer can move a note in the score editor, but cannot shorten a release or delay an attack while keeping the opposite edge fixed. The existing note selection and history path can support both edits before adding or removing notes changes how we identify them.

## What Changes

- Drag either edge of one existing note. Use the piano roll's own grid and snap, show the proposed length and commit once on a valid release. Keep the middle of even a short note available for moving it.
- Change start and duration together through one reversible operation. Preserve pitch, order, fields, placement and the surrounding score.
- Check a two-drag sequence on the shipped thirteen-degree tuning against Electron, saved XML and live TypeScript realtime and disk CSD on native Rust and both WASM hosts.
- Defer creation, deletion, multi-selection, clipboard, field and settings editors, audition and automatic scrolling. Keep the current editor layout.

## Capabilities

### Modified Capabilities

- `project-editing` — Resize one revision-bound note with exact undo and redo.
- `desktop-workbench` — Distinguish edge drags from body moves and cancel invalid previews.

## Impact

Extend the existing Rust piano roll operation, its WASM and JS consumers, differential tests and the GPUI score editor. Existing move payloads, XML, generation rules, dependencies, licenses and runtime permissions stay unchanged. Electron and the examples remain read-only references.
