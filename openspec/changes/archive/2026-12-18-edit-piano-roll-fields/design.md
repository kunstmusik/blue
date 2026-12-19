# Phase 34 design

## Context

Composers need to define custom note parameters before editing their values in a lane. A name, range or type change can silently rewrite several notes if it is handled as an ordinary form field.

## Goals / Non-Goals

Add the Additional Fields table to Properties. Expose the typed definitions in their saved order, add, rename, edit type and limits, change defaults and remove. Support reordering through the document API. Leave per-note editing and the field lane to Phase 35.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/FieldDefinitionsEditor.tsx`, `PianoRollPropertiesEditor.tsx`, `CommitNumberInput`, `AppSelect`, `patch-score-objects.ts` and `packages/blue-data/src/sound-objects/piano-roll.ts`. With one field and the form scrolled to the end, the muted heading starts at (12, 615), the black table at (12, 635), inputs at x = 21, 295, 638, 813, 987 and the red remove cross at 1162. The Add Field link starts at (12, 700) in both dock sizes. Captured both dock sizes using the running macOS Electron app, the shared theme and disposable copies of `examples/soundObjects/pianoRoll.blue`, first roll at beat five, dark mode, 1200 × 768 logical pixels, 2× display scale and 100% app zoom with expanded and compact docks. Reference source at `beeeaa9be`.

## Decisions

- Use strict operations bound to the roll, revision and definition index. Validate the entire change first. Definitions use the existing field name, type, minimum, maximum and default. Refuse duplicate, unrepresentable and reserved names or conversions that would silently clamp or round a note or default. Do not alter unedited legacy data. Require an unambiguous name for every field.
- Keep values attached to their definition even when a legacy note stores its fields in a different order. Preserve templates verbatim. Block a rename or removal while the roll or any note still references the field. Explicit removal drops only that column and undo restores its values and order. Also reject structural changes when nested substitutions cannot be resolved safely. A new field initializes all existing notes to its default. Edits to the default affect future notes. Pasting back into the same roll follows copied names through reorders and rejects an ambiguous change. The explicit paste wire format and cross-roll paste remain destination-ordered. Expose a typed move with no added toolbar control, as Electron has no reorder affordance.
- Use the current Properties draft, error and focus handling. A field edit commits on Enter, blur or save as one history step. Escape cancels the draft. A pending invalid value guards other actions. Record cancellation, stale actions, undo, redo, dirty state, save/reload and selection changes. No new window, picker, on-disk format or parameter identity scheme.

## Risks / Trade-offs

Revalidate the document, target and revision before committing. Keep identity and projection changes synchronized on replay. Verify cancellation, obsolete actions and invalid input. Cancel running playback only on a changed publication or replay. Revert the operation and its clients together if needed.

## Constitution and license review

Checked the portable and desktop boundaries, lifecycle and licensing before research and again after design. Original GPL-3.0-or-later work using the internal Electron reference and live TypeScript model with the existing Blue data MIT notice. No new dependencies, assets, third-party source, foreign interfaces or packaging. Check both locked inventories. No device playback or external project scripts.
