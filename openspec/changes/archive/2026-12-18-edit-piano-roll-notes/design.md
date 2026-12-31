# Phase 29 design

## Context

Phase 28 at `c1a94be84` supports local movement and resizing. Index-only selection fails when a preceding sibling disappears. Keep the existing public index and revision contract while resolving selection by identity.

## Goals / Non-Goals

Enter a single note and delete a selected note. Preserve placement, order, unrelated payloads, history and playback invalidation. Leave group editing, clipboard and its context menu for subsequent work. No audition, autoscroll, settings, library or pattern-source editing.

## Electron UI reference

Inspected the running dark macOS app at `c1a94be84` with a disposable `examples/soundObjects/pianoRoll.blue`, the six-beat placement at beat 5 and the score object editor expanded. See `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`, its `pianoroll/NoteCanvasMouseListener.ts`, `PianoRollCanvas.tsx` and `types.ts`. The Notes and Properties tabs sit above Override, template, Snap, Ruler and Test. Retain the existing GPUI Notes layout and read-only summary pending those features. There are no new icons or controls.

In the Electron capture with 1200 × 768 content at 2× and 100% app zoom, a 72 px pitch strip and 20 px ruler meet a 64 px beat grid with 15 px rows. At scroll 1470, Shift-down at (410, 650) on 8.00 shows a gray note at x = 392, y = 644.25, width 63 and height 13. Dragging to x = 474 gives width 127 through release. Selection changes the same gray-500 fill and gray-600 border to white and gray-300. Clicking it and pressing Backspace restored the original 11 notes. The compact capture used scroll 1528 and y = 672.

## Decisions

- In `score/piano/editing.rs` extend the named edit with `addNote {start, duration, octave, scaleDegree}` and `removeNote {index}`. Validate the placement, revision, new nonnegative start, advancing finite span and pitch before allocation. Append with the roll's own field defaults in definition order and no override, following Electron's note batch and the TypeScript PianoRoll model. Removal can leave an empty roll. Preserve existing signed historical notes. Use “Add Piano Roll Note” and “Remove Piano Roll Note” with the existing ChangeKind and JS change flag.
- Keep ordered compact note keys with their placement in the document's identity index. Allocate from its checked monotonic frontier. Detach and restore the complete event, slot and key through private inverses. Clones share the frontier. Use `piano_note_keys` for the desktop binding on inspection. Reconcile the prior selected key with the new ordered keys once per projection. Clear a missing selection or replacement. Undo restores a deleted note without guessing a selection. Keep public projection JSON unchanged.
- Reuse the GPUI pointer guards and one pending request. Shift-press on empty grid pins the pitch and floors the local beat to the roll snap. Initial duration is the step or five unzoomed pixels without snap. Follow Electron's nearest-end rounding with an additional step if the rounded duration falls below the raw duration. Enforce the minimum. Apply app zoom once. Use the actual release after a drag, keeping a click at the initial value. Keep the existing foreground preview, frozen extent and cancellation rules from Phase 28. Preserve prior selection on append.
- Route focused Delete and Backspace locally. Block destructive fallthrough even with no selection. Cancel a competing gesture before it can commit. Check live target, mode, focus, drafts and pane at delivery. The project editor alone submits changes. Only durable transitions refresh playback and dirty state. Save through existing publication.

## Risks / Trade-offs

Identical notes defeat value matching. Exercise middle removal, insertion on undo, branch after save and stale deliveries. Check XML, authored order and complete realtime and disk CSD against the live reference after each structural edit and reload. Keep original files and hashes intact. Roll back the operation, bindings and UI together. There is no file migration.

### Review finding on discrete fields

A valid explicit note can coexist with a fractional default that rounds beyond its maximum. Electron accepts a new note in that case, writes an out-of-range field and then rejects its own save. Reject the new edit before key allocation. In the shared piano reader, check the converted explicit or inherited value and diagnose an unsafe result at the field or note. Keep the definition itself readable when the default is unused. Use nearest rounding with ties upward as in the live TypeScript field definition. Java Blue `3ca3f405` uses `FieldDef` and `Field` to convert values on access. Retain the existing XML shape and avoid clamping the user's field. Add targeted tests for the addressable diagnostics, redo and canonical reload.

## Constitution and license review

Reviewed the boundaries before research and after design. Original GPL-3.0-or-later work in the existing portable, GPUI and test scopes. Use Electron behavior and live MIT Blue data comparisons. Retain `rust/LICENSE-blue-data-MIT`. No dependency, asset, packaging, foreign callback or new host access. Existing notices apply. Recheck both inventories. Device audio and project scripts remain opt-in.
