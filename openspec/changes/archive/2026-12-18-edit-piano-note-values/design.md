# Phase 35 design

## Context

A roll can define custom fields, but the composer still needs to edit individual values and override the template of one note. The Notes toolbar and lower editor must follow the exact same note selection as the grid.

## Goals / Non-Goals

Replace the static template label with the Override control and an editable note template for a single selected note. Add the field selector and value lane, single and group vertical drags, and the modified note gesture. Publish changes through the same document, history and save path as the grid. Leave snap and ruler controls to Phase 36. Keep audition a separate playback decision.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`, `pianoroll/NotePropertiesEditor.tsx`, `FieldEditor.tsx`, `FieldSelectorView.tsx` and `NoteCanvasMouseListener.ts`. The fixture adds gain (0–1, default 0.5) and step (discrete, 0–10, default 5) to the first roll. The check box starts at x = 8, the monospace input at x ≈ 81. The splitter is 12 px high. The selector ends at the 72 px pitch header, with 6 px pins at x = 75 and 331. At the compact lane height of 40 px the initial center is y = 711 and a 12 px upward drag changes gain to 0.9. Captured both dock sizes using the running macOS Electron app, the shared theme and disposable copies of `examples/soundObjects/pianoRoll.blue`, first roll at beat five, dark mode, 1200 × 768 logical pixels, 2× display scale and 100% app zoom with expanded and compact docks. Reference source at `0944741cc`.

## Decisions

- Expose note fields in definition order separately from note geometry. Retain authored XML value order. Apply index-addressed updates only to the captured roll and revision. Validate unique in-bounds targets, ranges, discrete values and finite numbers before swapping any value. A batch has one inverse. Empty template text or text equal to the global template restores inheritance as on reload.
- Follow the selected note keys. Permit overrides only for one note. Checking Override starts a draft with the inherited template. Apply text on blur, Enter or save. Escape cancels. Unchecking removes the override. Never apply a blurred or detached draft to another selection. Reuse draft settlement and protect editor shortcuts.
- Share horizontal position and selection between the grid and the field lane. Use a 5 px vertical margin and 1.5 px edge snap. Clamp previews to the range and round discrete values as Electron does. Drag a pin, Shift-toggle it, or use Ctrl or Command while dragging a note vertically (200 logical px per range). Track the selected definition in the editor, never in the project. No extra project mutations for layout or selection. A stale or cancelled drag leaves no durable values.

## Risks / Trade-offs

Revalidate the document, target and revision before committing. Keep identity and projection changes synchronized on replay. Verify cancellation, obsolete actions and invalid input. Cancel running playback only on a changed publication or replay. Revert the operation and its clients together if needed.

## Constitution and license review

Checked the portable and desktop boundaries, lifecycle and licensing before research and again after design. Original GPL-3.0-or-later work using the internal Electron reference and live TypeScript model with the existing Blue data MIT notice. No new dependencies, assets, third-party source, foreign interfaces or packaging. Check both locked inventories. No device playback or external project scripts.
