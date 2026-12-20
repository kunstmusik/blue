# Tasks

## 1. Score target menu

- [x] 1.1 Capture the current Electron states described in the design before modifying GPUI. Confirm target hierarchy and tall-row order on the insert study and a linked Track.
- [x] 1.2 Use the Phase 66 projection in `apps/blue-gpui/src/workbench/timeline/layer_controls/header.rs`. Add A and the nested chooser, the assignment markers and owner labels, and Clear All and Cleanup Missing. Bind chooser focus and dismissal to its GPUI host.
- [x] 1.3 Route assign, move, removal, cleanup, selection and color through the existing project editor and Phase 66 typed commands. Add selected-line name, target path, color and wrapping arrows where the row permits. Check targeted refresh and existing playback invalidation. Test a custom color reassigned via A, seeded and already disabled lines, removal, blocked deletion of a retained curve and reassignment. Verify no live parameter writes.
- [x] 1.4 Cover present, unlinked, missing and obsolete targets, nested rows, same-caption effects, focused popup dismissal and delayed callbacks in timeline header tests. Exercise assignment, undo/redo, save/reopen and explicit replay on a disposable fixture.

- [x] 1.5 Keep Score open during arrangement assignment enable, disable, renumber and rename, Mixer toggle, effect and send reorder and removal, and undo/redo. Verify catalog freshness, invalidation of the open menu, and recovery by cycling past missing or unavailable lines in both directions.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify that the implementation uses existing GPL-3.0-or-later scope, UI primitives and fixtures. Compare notices and inventories if the integrated diff affects a dependency or asset.
- [x] 2.3 Review — Obtain independent review of owner targeting, draft settlement, popup lifecycle, undo and replay. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with source revision, checks, visual findings and outstanding limits.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of menus and headers at both baseline sizes and zooms, with compact and tall rows and docked and floating focus.
