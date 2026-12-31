## Context

Phase 257c builds on the Phase 110 and 146 desktop evidence. At 00e696aa3 each sequential render resets the shared clock only at engine startup. The previous rendering state survives compilation of the next item. The dialog cannot explain a mid-batch failure.

## Electron UI reference

At 00e696aa3 see packages/blue-app/src/renderer/components/workbench/panels/FreezeOperationDialog.tsx and packages/blue-app/src/main/freeze-score-objects.ts. Electron shows a phase summary and ordered rows with object, file and status, expandable output for the selected item and cancellation until terminal dismissal. Use two selected GenericScores from a disposable rust/fixtures/sine.blue with a second 660 Hz phrase on the same layer. Compare the first staged and second active if reproducible, completion and cancellation at dark 1200×768 100% and 900×650 120%, recording platform and scale.

Baseline captures at 00e696aa3. Electron used two same-name Sine Phrase items at beats 0 and 2.25 on macOS, dark at 2×. The centered dialog was 840×263 CSS units at 1200×768, 100% and approximately 525×262 at 900×650, 120%. The reference exercised the real renderer with a controlled Freeze store in running, cancelling, cancelled and completed states. It showed a first rendered row, a second running row at 68%, a collapsed Output area, summary and bottom actions. These are comparisons of presentation without an engine. Compare with the same selection and job states in GPUI, and prove worker behavior separately.

Keep GPUI's existing centered 490-unit disk dialog, title, Body 13/16 text, shared bounded log, path and single Cancel changing to Close. Use compact 24-unit rows, semantic colors, text statuses and selection order to disambiguate duplicate names. Keep focus, keyboard Escape and disabled cancellation while waiting for retirement. Keep the aggregate log and final accepted path. Defer parallel rendering and per-row consoles to avoid extra performers and output retention.

## Decisions

The worker derives immutable labels from the captured document and publishes only the current sequential step to the job. A polling view reads a coherent step and that item's own processed time. Earlier rows are staged and later rows queued. Only a successful history commit marks rows complete. Cancellation or failure must never imply partial success. Limit layout to visible rows. Ordinary disk exports keep their own phase and clock.

Use the existing job cancellation token for compilation, rendering and the single publication fence. Check at transitions so cancellation after staging drops the private waves. Preserve authority checks for document, revision, selection, owner, drafts, permissions, root and file identity. On failed publication retain the existing version-checked rollback. Keep accepted waves across undo. Reverting the presentation requires no file migration.

## Constitution and license review

Original work in the existing GPL-3.0-or-later desktop scope. Electron supplies workflow references only. Existing disposable sine fixture, no imported assets, dependencies, packaging or notice changes, Node helpers or new platform services. Use the same GPUI, host and engine paths on macOS, Linux and Windows. Separate simulated, silent engine and visual checks and record untested platforms. Preserve existing filesystem race limitations, script permissions and typed history.
