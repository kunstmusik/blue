# Phase 32 tasks

## 1. Implementation

- [x] 1.1 Document owner — Add settings projection, atomic validation and exact inverse to `score/piano/editing.rs`. Check errors, history, keys, override handling and XML in `tests/piano_roll.rs`.
- [x] 1.2 Consumer owner — Cover strict settings operations in `rust/js`, `rust/parity/piano-roll27.mjs` and the native driver. Compare all five fields, XML, both CSD profiles and reload with live TypeScript on native and WASM. Check compilation cancellation, no-ops and failures.
- [x] 1.3 Editor owner — Add the tabs, form, prepared inputs, focus and edit requests in `workbench/piano_roll.rs` and its modules. Test controls, gestures, constraints and cancellation in `workbench/timeline/tests/piano_roll/`.
- [x] 1.4 Workbench owner — Settle property drafts through `workbench/score_panel.rs` and existing command boundaries. Cover save and reopen, history, navigation, playback and conflicts in integration tests. Update the desktop guide.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:test`, desktop format, locked Clippy and build checks, workspace tests and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check source, notices and both Cargo inventories against the design.
- [x] 2.3 Review — Independently challenge draft, history, wire, focus and stale command edge cases after integration. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md`, `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures of the Properties tab and form at both dock sizes.
