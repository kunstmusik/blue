# Phase 30 design

## Context

Phase 29 at `35af1ca5d` supplies runtime note keys, guarded input, exact private inverses and local coordinate helpers. Group operations use a single revision and one placed roll.

## Goals / Non-Goals

Edit a selection as one action without per-note history. Defer clipboard and context menu, audition, edge scrolling, field lanes and roll settings. Preserve all existing single-note operations.

## Electron UI reference

Inspected the running macOS Electron editor and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx` with its `pianoroll/NoteCanvasMouseListener.ts` and `PianoRollCanvas.tsx` at `35af1ca5d`. The reference sources are unchanged since `c1a94be84`. Used a disposable `examples/soundObjects/pianoRoll.blue`, beat-five placement, dark mode, 1200 × 768 content, 2× display and 100% zoom. In the expanded capture the 72 px pitch column, 20 px ruler, 64 px beats and 15 px rows meet at (72, 568.25). Retain Notes above template and snap, without new buttons or icons.

At scroll 1470 drag from (111, 605) to (238, 646). The marquee uses `--color-app-focus` (#60a5fa) at 10% fill and 60% one-pixel border. On release 8.00 and 8.02 turn white with gray-300 borders and both pitch marks turn green. Shift-click (174, 620) twice to toggle 8.02. Drag (160, 650) to (224, 635) for 8.01 and 8.03 starting at x = 136. Drag the left edge from x = 138 to 202 at y = 635 for x = 200 and width 191. Backspace leaves nine notes. Select All includes hidden rows. In the small dock at scroll 1528 click (174, 672) then Shift-click (430, 657) for two different start times. Check visual state and deletion there too.

## Decisions

- Extend the existing named patch with `moveNotes {notes: [{index,start,octave,scaleDegree}]}`, `resizeNotes {notes: [{index,start,duration}]}` and `removeNotes {indices}`. Rust variants use `PianoNoteMove` and `PianoNoteResize` with the corresponding snake case fields. Reject positional records, duplicates, empty lists and invalid values before writing. Apply existing per-note validation, including historical no-ops. Keep inverses private. Resolve all indices at the captured revision. Remove in descending slot order and restore ascending or use an equivalent ordered splice. Avoid whole-project copies. One label per group.
- The editor owns ordered selected indices for its current projection. On refresh map survivors by note key, never by note value. Keep click order for future clipboard anchoring. Use authored order for rectangle, Select All and paint. Check membership efficiently. Shift-click on a hit toggles it. Plain press on a selected note preserves the group. Clear on an empty click. Select All and deletion stay local to the focused roll. Do not let input commands target the parent score.
- Use the existing capture and delivery guards. An empty drag shows a clipped marquee. On release intersect full authored rectangles including touching boundaries. Use the last actual pointer on release. Cancel stale gestures when visibility, focus, layout, revision, selection, or command ownership changes. Read-only selection may remain transient. Never publish a partial batch.
- For a body move apply one roll-local time delta and clamp one shared pitch delta to the group's tuning or MIDI limits. Keep signed starts and historical pitch on horizontal moves. For resize constrain the shared delta by the shortest duration and, on the left, the earliest start. Snap the grabbed edge using Phase 28 arithmetic. Recheck bounds after snap to avoid a negative start or a short duration. Leave infeasible left trims unchanged. Preserve exact values for a zero displacement. Retain GPUI's foreground preview over siblings and frozen extent, where Electron uses authored paint order. Only commits and history transitions invalidate playback.

## Risks / Trade-offs

A loop of individually committed patches could expose partial chords. Exercise late invalid input, unsorted removal, duplicates, no-ops, branches, mixed starts, off-grid snap and overlap. Verify XML and both CSD profiles independently after each change. Keep current wire shapes for single notes and roll back new consumers with the new variants if necessary.

## Constitution and license review

Reviewed the shared model, editor, lifecycle and validation rules before research and after design. Original GPL-3.0-or-later code and tests using internal Electron behavior and the live MIT TypeScript reference. Retain the data notice. No new dependencies, assets, XML types, host access, foreign callbacks or packaging. Check both Cargo inventories. No device audio or project script execution.
