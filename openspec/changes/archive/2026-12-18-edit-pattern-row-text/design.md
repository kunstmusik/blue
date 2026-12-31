## Electron UI reference

At revision `b35d139bb`, inspect `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PatternObjectEditor.tsx`, its text roles, theme and the Phase 24 macOS screenshot. Use the same disposable four-row Pattern C, Pulse selected, dark theme, 1200 × 800 logical window, 2× display and 100% zoom. The row label and the input beside Pattern Score show the same name above a left-aligned monospace text area on the main background. The name input is 112 logical pixels wide. Preserve the grid geometry and verify the view after editing. No new toolbar.

## Ownership and behavior

Use separate typed operations for a name and a score, each bound to document, revision, placement and row. Validate XML characters, preserve whitespace and edit only that field. A name change leaves music intact. A changed multiline score may alter playback or temporarily fail generation. Never replay a stale success. Prove a name and score change against the live TypeScript model on the original PatternObject example, checking XML, reload, realtime and disk CSD independently.

The pattern view owns the active row field and restores the canonical value on Escape. Group typing until field commit so a single undo restores the previous value. Enter can finish a single-line name. A newline in a score is content. Settle valid text on focus transfer, commands, row and object changes and close. A cancelled or stale callback cannot retarget or discard newer data. Retain the edit if publication fails. Keep the per-window history, playback stop and Save As prompt guards. Undo the change by reverting the additive API and its desktop controls together.

## Interaction choices

A single click selects a row. Double-click enters the inline name field. Reuse its buffer in the bottom name field and compare against its initial visible content. The single-line widget filters some whitespace from historical names. Preserve untouched authored data exactly. Intercept plain Enter only in the focused name outside composition. Keep text read-only during an unresolved inspector edit. Recheck for new row input when a file dialog returns.

## Constitution and license review

Original GPL-3.0-or-later changes in the existing Rust and desktop scopes. Electron and the TypeScript data model are behavioral references. Use the existing assets and dependencies and preserve notices. No new host access or migration.
