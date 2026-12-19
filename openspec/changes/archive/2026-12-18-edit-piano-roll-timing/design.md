# Phase 36 design

## Context

The roll already carries its own snap and ruler settings. Composers need to change them in Notes and see what will snap without changing the project grid.

## Goals / Non-Goals

Replace the read-only snap label with a split button and the local Alt+S shortcut. Add the Ruler dialog and draw the primary and optional secondary local rows using local or global formats. Keep the existing global controls independent. Preview-score generation, editor magnification and note audition are separate work.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`, `pianoroll/PianoRollSnapButton.tsx`, `PianoRollRulerConfigDialog.tsx`, `TimeBar.tsx`, the score snap menu and ruler. The snap label and arrow are separate buttons, 22 px high at x ≈ 987 and 1063 with Ruler next. Retain the grouped menu including Triplets, Time, SMPTE, Sample and Auto. The centered configuration dialog is 384 × 349 logical px, with a global checkbox, primary format, secondary enable and format, Cancel and OK. The Test button generates a preview score in Electron and is outside this change. Captured both dock sizes using the running macOS Electron app, the shared theme and disposable copies of `examples/soundObjects/pianoRoll.blue`, first roll at beat five, dark mode, 1200 × 768 logical pixels, 2× display scale and 100% app zoom with expanded and compact docks. Reference source at `3f119b97f`.

## Decisions

- Project typed snap and ruler edits onto one placed roll. Validate format names and booleans at the document boundary. Preserve unrelated XML including legacy timing state through undo. Selecting a step and enabling snap are independent operations. Do not apply an edit to the project's global snap or global format.
- Use local time from beat zero with the existing score time projection and formatter. When the roll follows global settings, use the project formats and secondary flag but keep the local settings intact. Project both the authored values and the effective formats for native and JavaScript clients. The optional second format is absent when disabled. Use the initial tempo and the score editor's integral sample rate for elapsed and sample labels and the full tempo map for SMPTE. Budget ticks for the visible range including a small left overlap for labels. No transport gesture belongs on these local labels.
- The active Notes view owns keyboard shortcuts, the menu, and uncommitted dialog settings. Guard against stale revisions, project or selection changes, text input, duplicate activations and window closure. Cancel, Escape and dismissed dialogs must not publish. Accepting the dialog commits a single edit with focus returned to the roll. Use existing zoom and panel constraints.

## Risks / Trade-offs

Revalidate the document, target and revision before committing. Keep identity and projection changes synchronized on replay. Verify cancellation, obsolete actions and invalid input. Cancel running playback only on a changed publication or replay. Revert the operation and its clients together if needed.

## Constitution and license review

Checked the portable and desktop boundaries, lifecycle and licensing before research and again after design. Original GPL-3.0-or-later work using the internal Electron reference and live TypeScript model with the existing Blue data MIT notice. No new dependencies, assets, third-party source, foreign interfaces or packaging. Check both locked inventories. No device playback or external project scripts.
