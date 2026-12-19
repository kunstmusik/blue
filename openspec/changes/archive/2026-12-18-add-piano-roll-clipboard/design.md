# Phase 31 design

## Context

At `680d5705c` the placed roll has an ordered selection and one reversible removal. Its compact drawing projection intentionally omits note fields and template overrides. Copy detached payloads from the document on demand.

## Goals / Non-Goals

Reuse a phrase within a project, including across placements, with one edit per cut or paste. Keep payloads out of system text and score clipboards. No new OS integration, field UI, settings, edge scrolling, audio audition or change to XML.

## Electron UI reference

Captured the running macOS Electron application before implementation with sources unchanged at `680d5705c`. Inspected `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`, `pianoroll/NoteCanvasMouseListener.ts`, `renderer/styles/index.css`, the piano roll clipboard store and `shared/project-editor/patch-score-objects.ts`. Used disposable copies of `examples/soundObjects/pianoRoll.blue`, the first roll at beat 5, dark theme, 1200 × 768, 2× display, 100% app zoom and the 312 and 232 px dock equivalents at scroll 1470 and 1528.

Click (160, 650), Shift-click (160, 620) then Cmd+C. A blank click at (410, 650) and Cmd+V puts gray notes on 8.00 and 8.02 at x = 392 with 255 px visible widths. Select the copies, Cmd+X then Cmd-click the empty location. The count progresses 11 → 13 → 11 → 13. In the compact dock use only 8.00 at y = 672. Right-clicking (220, 650) or (220, 672) records the target without changing the selected copies. The menu is at (222, 605), 176 × 163, radius 8, a one-pixel muted border, #1e1e3a background and #eef4ff text, 13 px Roboto, 32 px rows and 12 px side padding. Copy, Cut, Paste, a one-pixel separator, Remove and Select All have no icons or shortcut column. Match keyboard, dismissal and highlight behavior and scale logical sizes with zoom.

## Decisions

- Add strict `PianoRollEdit::PasteNotes { notes: Vec<PianoNotePaste> }` (`pasteNotes`). Each named record has absolute `start`, `duration`, `octave`, `scaleDegree`, ordered `fieldValues` and nullable `noteTemplate`. Reuse the current guarded placement and revision, one label “Paste Piano Roll Notes”, fresh keys in insertion order and exact private removal/restoration. Validate every member before allocating keys or publishing any note. Reuse time, pitch, discrete conversion, canonical template and XML validation. Reject unsafe or extra fields and fill omitted trailing values from target defaults. Keep the existing compact projections and single-note wire records.
- Expose native `ProjectDocument::copy_piano_notes(&self, target: &str, indices: &[usize]) -> Result<PianoNoteClipboard, EditError>`. A detached cloneable `PianoNoteClipboard` computes `paste_at(&self, roll: &PianoRollProjection, start: f64, octave: i64, scale_degree: i64) -> Result<PianoRollEdit, EditError>`. Use selection order, minimum start for time, first selected pitch for pitch, and preserve relative start and pitch offsets. Calculate source intervals in source degrees, then add to the destination pitch in its own degrees (12 in MIDI). This keeps the anchor under the pointer across tunings where Electron mixes degree counts. Map fields by definition index. Reject data loss instead of dropping extra fields or accepting invalid XML. Report a useful diagnostic.
- Keep one transient note clipboard per project window across placement changes. Copy does not affect selection or history. Use the existing removal command for Cut with a semantic cut label. Publish its detached clipboard only on a successful removal. Keep the previous clipboard on rejection. Undo and redo change project data only. Paste appends in clipboard order and retains surviving selection. The clipboard holds no runtime keys, history or GPUI objects.
- The focused roll handles Cmd/Ctrl+C/X/V and existing Edit actions without stealing text, score or other project commands. Record a floor-snapped local paste target on grid press and secondary click, reset on target change, and use (beat 0, octave 8, degree 0) if unset. Modifier-click on an empty cell pastes directly. A menu action uses its captured target and selection and the same delivery path. Allow copy in a readable roll. Require current editable ownership for mutation. Cancel on stale revision, selection, dock, geometry, focus, window or prompt. Escape, blur and dismissal leave no edit. Only successful history transitions invalidate playback.

## Risks / Trade-offs

Guard against partially allocated keys, positional records, stale menu actions, malformed text, a late invalid field, losing clipboard contents on a rejected cut, retargeting after selection changes, and repeated paste. Exercise the same history path from keyboard and popup. Test save and reload with nondefault fields and template overrides and compare both CSD profiles after each edit. Rollback removes the new patch and its consumers together.

## Constitution and license review

Reviewed root and scoped Rust and desktop ownership, lifecycle, history and validation guidance and existing licenses before research and after design. Original GPL-3.0-or-later implementation using internal Electron behavior and the live MIT TypeScript data reference with existing notice preserved. Check both Cargo inventories. No new third-party code, dependencies, assets, generated tables, distribution changes or foreign callbacks. Keep all copying and validation in memory, renderer data prepared by the owner, publication through project history and existing file workers unchanged. No embedded project scripts or audio-device execution.
