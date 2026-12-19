# Phase 30 — Select and edit groups of piano roll notes

## Why

Editing a chord one note at a time risks changing its intervals and creates a separate history entry for every voice. Phase 29 provides the stable identities needed to select multiple notes safely.

## What Changes

- Shift-click notes, drag a selection rectangle from empty space or use Select All in the focused roll.
- Move, trim or remove a selection as one reversible change. Keep each note's pitch relationship, authored data and identity.
- Keep the selection local to the editor. Defer clipboard commands, popup actions, audition and automatic scrolling.

## Capabilities

### Modified Capabilities

- `project-editing` — Atomic, revision-bound edits to a set of existing notes.
- `desktop-workbench` — Piano roll group selection, preview and submission.

## Impact

Extend the existing portable operations, typed consumers, parity checks and GPUI editor. Reuse the verified XML types and runtime note keys. No new storage, dependencies or host access. Electron and the live TypeScript package remain the references.
