# Phase 29 tasks

## 1. Implementation

- [x] 1.1 Portable owner — Extend `editing/identity.rs` and `score/piano/editing.rs`. Test defaults, invalid and stale operations, identity, exact inverse replay, branching, fields and overrides in `tests/piano_roll.rs`.
- [x] 1.2 Consumer owner — Extend `rust/js`, the native XML driver and `rust/parity/piano-roll27.mjs`. Check strict shapes, JS compilation cancellation and differential XML, diagnostics, reload and both CSD profiles on all targets.
- [x] 1.3 Desktop owner — Extend `workbench/piano_roll.rs`, geometry, drawing and focused routing. Cover snap, zoom, preview, cancellation, draft guards and keyboard focus in GPUI tests.
- [x] 1.4 Integration owner — Bind note keys in `project/inspection.rs`, test selection after sibling edits, undo, redo, branching, save/reopen and playback invalidation. Update the app guide.
- [x] 1.5 Review correction — In `score/piano.rs` and the parity cases cover discrete rounding, unsafe defaults and atomic load or edit rejection. Update `openspec/specs/project-xml/evidence.md`.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:test`, locked desktop format, Clippy and build checks, workspace tests and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check both Cargo inventories, notices and provenance against the design.
- [x] 2.3 Review — Independently challenge the integrated edit, history, selection, competing input and wire behavior. Fix findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare Electron and GPUI captures for entry, selection and removal at both dock heights. Record controls, geometry, styles and differences.
