# Phase 31 tasks

## 1. Implementation

- [x] 1.1 Document owner — Implement detached native copy, validated paste and exact replay in `score/piano/editing.rs` and its modules. Cover late errors, fields, tuning, labels, key stability and branch replay in `tests/piano_roll.rs`.
- [x] 1.2 Adapter owner — Test `pasteNotes` in `rust/js`, `rust/parity/piano-roll27.mjs` and the native driver with live TypeScript XML, CSD, reload, stale errors and compilation cancellation on native and both WASM targets.
- [x] 1.3 Editor owner — Connect note clipboard, focus and command ownership, target capture and guarded delivery in `workbench/piano_roll.rs`, `score_panel.rs` and the project editor. Exercise keyboard, history, rejection, placement changes, text and playback in `workbench/timeline/tests/piano_roll/`.
- [x] 1.4 Menu owner — Add the Electron-style context menu, dismissal and stale command guards under `workbench/piano_roll/`. Test actual routing, geometry, undo and persistence. Update the desktop guide.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:test`, desktop format, locked Clippy and build checks, workspace tests and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check source, notices and both Cargo inventories against the design.
- [x] 2.3 Review — Independently challenge clipboard, history, wire, focus and stale command edge cases after integration. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures of clipboard actions and menus at both dock sizes.
