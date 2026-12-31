# Phase 51 tasks

## 1. Implementation

- [x] 1.1 Support typed preset and folder creation, update, synchronization, rename, move, copy and removal. Preserve preset IDs, selection and modified state across XML, undo and redo.
- [x] 1.2 Expose the preset tree to desktop and WASM. Test nested and same-name folders, invalid destinations and atomic rejection.
- [x] 1.3 Add the preset bar actions and manager with typed dispatch and explicit acceptance for destructive edits. Keep deferred actions bound to the project, revision and frame.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm rust:ui:test`, locked fmt, build and both Clippy configurations, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck provenance, licenses and notices.
- [x] 2.3 Review — Independently review the integrated work, fix findings and rerun affected checks.
- [x] 2.4 Evidence — Record verification and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures at normal and constrained sizes and zoom. Record differences.
