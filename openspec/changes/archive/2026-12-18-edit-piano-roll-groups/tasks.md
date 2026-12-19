# Phase 30 tasks

## 1. Implementation

- [x] 1.1 Model owner — Add strict atomic group variants and private replay in `score/piano/editing.rs`. Test invalid late members, no-ops, order and keys in `tests/piano_roll.rs`.
- [x] 1.2 Consumer owner — Extend `rust/js`, `rust/parity/piano-roll27.mjs` and the native XML driver. Compare the three commands with live TypeScript at each step and reload on native and both WASM targets. Verify compilation cancellation and payload rejection.
- [x] 1.3 Geometry owner — Cover intersection, snap, zoom, pitch limits and mixed group trim constraints in `workbench/piano_roll/geometry.rs` and its tests.
- [x] 1.4 Editor owner — Extend `workbench/piano_roll.rs` and drawing for group selection, gesture capture, guarded delivery and local keyboard commands. Test preview, cancellation, history, identity, save, branching and playback in `workbench/timeline/tests/piano_roll/`. Update the GPUI guide.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:test`, desktop format, locked Clippy and build checks, workspace tests and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check source, notices and both Cargo inventories against the design.
- [x] 2.3 Review — Independently challenge history, wire, gesture and selection edge cases after integration. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures of group selection and editing at both dock sizes.
