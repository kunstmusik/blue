## Electron UI reference

At revision `3eada6838`, inspect `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PatternObjectEditor.tsx`, CommitNumberInput, `patch-score-objects.ts` and the macOS dark screenshot of Pulse & Line from Phase 25. Use 1200 × 800, 2× display, 100% zoom, the same placement, muted Bass and dock. The Beats and Sub fields are 48 × 22 logical pixels and the count follows. The left column ends with four equal controls in the order up, down, add, remove. Preserve the grid, theme, scroll alignment, text handling and a compact numeric input with keyboard stepping. Compare a matched GPUI capture before delivery. The separate Test action remains out of scope.

## Ownership and behavior

Extend the existing revision-bound commands. Follow `packages/blue-data/src/sound-objects/pattern-object.ts` for a blank pattern, moving to the final index, preserving existing steps when changing beats, and clearing all steps on a subdivision change. Only the edited axis must be in 1–64. Keep unusual imported dimensions intact. Use checked allocation before publication, a 16 MiB step-data growth limit for one edited grid, and the existing XML depth check before adding. Full file publication still checks the entire document.

Keep restore operations private. Move or remove the entire payload including dormant values, restore it exactly on undo and redo, and never synthesize an inverse from the new grid. Carry positional change information for one target and one revision so the desktop follows the selected row through permutations and inverse operations. Do not match by label or contents. On removal choose the successor or previous last row. Keep zero rows editable and preserve focus, cancellation, playback invalidation and competing draft rules. Numeric inputs use the same revision and interaction checks as row text. Failed, cancelled and unchanged edits cannot consume redo.

Verify the original PatternObject example on native Rust, Node WASM and Chromium WASM against TypeScript, including XML reload and both CSD profiles. Use native inverses to exercise history. No new public history API or migration. Revert the additive commands and controls together for rollback.

## Interaction decisions

Use whole numbers in the supported range. Reject a numeric prefix followed by invalid characters even where Electron can parse the prefix. A committed dimension, a no-op and a cancelled edit each settle through the existing draft path. Buttons bind to the displayed placement and revision. Row commands also bind to the selected position. Retain the score and name buffers when a known permutation moves their row, and replace them when their row is removed.

## Constitution and license review

Original GPL-3.0-or-later changes in the existing Rust and desktop scopes. Electron and the TypeScript data model are behavioral references. Use the existing assets and dependencies and preserve notices. No new host access or migration.
