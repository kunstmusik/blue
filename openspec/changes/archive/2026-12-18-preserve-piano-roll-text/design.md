# Phase 36.1 design

## Context

Editing the last number in a template can silently concatenate Csound tokens. The single-line controls and their paste handlers drop tabs or line breaks. The document also refuses unrelated edits to fields with historical names that would be invalid as new names.

## Goals / Non-Goals

Preserve significant whitespace in the shared and per-note templates, instrument ID and field names. Keep the existing layout, keyboard flow, focus and history. Apply current naming rules to new and renamed fields without rewriting loaded names. No new field syntax, XML migration, wire operation or UI commands.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/PianoRollPropertiesEditor.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/NotePropertiesEditor.tsx`. The controls occupy a single row. Use the prior matched Properties, Additional Fields, Notes and Override captures as the baseline. Preserve the actual source and do not join tokens even where a single-line widget would normalize paste. Captured both dock sizes using the running macOS Electron app, the shared theme and disposable copies of `examples/soundObjects/pianoRoll.blue`, first roll at beat five, dark mode, 1200 × 768 logical pixels, 2× display scale and 100% app zoom with expanded and compact docks. Reference source at `949f7327d`.

## Decisions

- Keep draft buffers lossless for tabs, CR and LF, including actual clipboard paste. Use existing Kit text controls with a one-row presentation and no soft wrap. Retain numeric parsing, composition checks, Escape, Enter, Tab and normal selection. Do not silently convert input to a different template or name.
- Keep rejecting blank or XML-invalid names. An existing nonblank field with a legacy spelling may change its numeric settings without a rename. Retain unique identity, numeric and template-reference checks. Reject invalid new names and invalid renames without publication. Do not alter unrelated serialization policy.
- Verify persisted edited text, save/reopen, undo/redo, unchanged sibling values and CSD where renderable. Use XML character references in tests and exercise an edit that touches only a trailing value.

## Risks / Trade-offs

Revalidate the document, target and revision before committing. Keep identity and projection changes synchronized on replay. Verify cancellation, obsolete actions and invalid input. Cancel running playback only on a changed publication or replay. Revert the operation and its clients together if needed.

## Constitution and license review

Checked the portable and desktop boundaries, lifecycle and licensing before research and again after design. Original GPL-3.0-or-later work using the internal Electron reference and live TypeScript model with the existing Blue data MIT notice. No new dependencies, assets, third-party source, foreign interfaces or packaging. Check both locked inventories. No device playback or external project scripts.
