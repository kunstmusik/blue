## Implementation

- [x] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/jmask/TableEditor.tsx and capture the reference states in design.md before implementation.
- [x] 1.2 Extend jmask/tests.rs and graph.rs tests for endpoints, overlapping hit regions, limited height, scroll and zoom. Verify Escape, blur and a stale release after undo clear transient feedback without editing. Confirm one accepted move and numeric fields agree after reopen.
- [x] 1.3 Add transient hover and drag readouts to graph.rs using the existing plot coordinate conversion and clear them on gesture teardown.
- [x] 1.4 Record the generation boundary in openspec/specs/csd-generation/evidence.md. Recheck rust/parity/jmask.mjs against packages/blue-data/src/sound-objects/jmask/generators.ts for singleton and Heap draw consumption. Document ambient Electron versus deterministic Rust order without asserting equality of unrelated unseeded sequences.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
