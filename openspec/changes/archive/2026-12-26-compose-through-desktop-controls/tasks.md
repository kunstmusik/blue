## 1. From Welcome through reopen

- [x] 1.1 Desktop comparison owner — Inspect the Electron shell, Score and object editors and repeat the relevant workflow at both sizes. Record revisions, input methods, nested insertion, reordering and any first blocked step in design.md. Confirm overlap with exchange-authored-composition task 1.5.
- [x] 1.2 GPUI test owner — Extend apps/blue-gpui/src/workbench/offline/tests/authoring.rs with an ordinary input-driven path using the Welcome and file test patterns in apps/blue-gpui/src/workbench/files_test.rs. Create two assignments, groups, layers, nested roll, notes, sibling pattern, tempo and meter. Assert authored values without seeding the model.
- [x] 1.3 GPUI test owner — Reorder group and layer, verify stable targets and note and layer Undo and Redo. Cancel the first picker, save successfully, edit, undo to clean, close and reopen. Verify assignments, authored values, order, saved XML and regenerated events. Record substitutions explicitly.
- [x] 1.4 Integration owner — Reproduce and resolve GPUI obstacles with focused regressions and scoped visible changes as needed. Rerun the continuous path. Keep the reopened project available for the opt-in Phase 251 audio continuation. Record exact input and outstanding steps separately from the prepared exchange study.

## Delivery

- [x] 2.1 Checks — Run focused `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files. Separate simulated coverage from native and physical checks per platform.
- [x] 2.2 Licensing — Confirm original desktop tests and unchanged dependencies, notices and packaging against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of input substitutions, history, target identity, saved data, failure paths, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, the cumulative workflow in openspec/electron-parity.md and the roadmap. Keep unmatched interactions and audio checks open. Run `pnpm spec:ready compose-through-desktop-controls` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of authoring and reopened states at both sizes. Record presentation and interaction differences, unavailable controls and remaining platform checks.
