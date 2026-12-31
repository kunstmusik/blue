# Phase 36 tasks

## 1. Implementation

- [x] 1.1 Document owner — Implement strict snap and ruler settings operations, projections, validation, effective settings and replay in `score/piano/editing.rs` and its modules. Test errors, identity, commit, undo, redo, dirty and reload in native tests.
- [x] 1.2 Consumer owner — Update `rust/js`, the native driver where needed and `rust/parity`. Compare XML and both CSD profiles before and after reload with live TypeScript across native and WASM. Verify rejection, unchanged edits and compile cancellation.
- [x] 1.3 Editor owner — Match the grouped snap menu and ruler dialog, render the configured local rows and guard focus and keyboard input. Verify interactions in `workbench/timeline/tests/piano_roll/`.
- [x] 1.4 Workbench owner — Integrate settlement, publication, cancellation and replay. Verify the user workflow and update the desktop guide.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:test`, locked Clippy and build checks, workspace tests and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck provenance, notices and both locked inventories.
- [x] 2.3 Review — Independently challenge wire, history, focus, failure and stale input behavior after integration. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures at ordinary and constrained sizes. Record differences and zoom checks.
