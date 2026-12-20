## 1. Project workspace

- [x] 1.1 Add on-demand project registration, menu, shortcut, focus, docking and restore through apps/blue-gpui/src/workbench/registry.rs and related frame handlers. Test two owners and repeated reveal.
- [x] 1.2 Build the authored table, split, informational signature, Code and Comments under workbench/opcodes. Verify same-name selection, empty state, long lists, zoom and constrained layouts.
- [x] 1.3 Coordinate both editor buffers with workbench/drafts.rs and typed project history. Cover selection, cancellation, IME, competing edits, stale callbacks, save, close, playback and undo across a savepoint.
- [x] 1.4 Exercise a floating panel, guarded history, keyboard routing and save/reopen in workbench tests.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify existing asset, dependency and notice scope.
- [x] 2.3 Review — Independently challenge editor ownership and layout. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with checks and remaining limits.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at 1200×768 and 900×650 with 100% and 120% zoom respectively. Verify detached focus separately.
