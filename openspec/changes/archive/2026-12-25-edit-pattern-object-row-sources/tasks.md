## Implementation

- [x] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/score/PatternLayerHeader.tsx and capture the reference states in design.md before implementation.
- [x] 1.2 Use rust/crates/blue-data/tests/pattern_grid.rs and rust/parity/pattern-grid24.mjs to compare cell and row text changes with live TypeScript. Exercise named fields, stale and wrong-kind targets, private replay rejection, native and both WASM consumers.
- [x] 1.3 Add the checked source operation in pattern_grid.rs and expose it to the existing Rust and WASM adapters. Bind inspection.rs and both header actions (Properties and Edit Sound Object) to the same source and close the editor safely on removal.
- [x] 1.4 Use timeline/tests/header_context.rs to edit the second source after reordering. Verify one history step, identity, save/reopen and two distinct trigger times in generated notes. Cancel a competing draft, delete the row, then deliver an old reply.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify` with native, Node WASM and Chromium against live TypeScript, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
