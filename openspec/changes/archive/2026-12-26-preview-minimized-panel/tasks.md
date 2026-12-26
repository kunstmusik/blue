## Implementation

- [x] 1.1 Inspect fresh Electron and pre-fix GPUI captures as specified in the design. Reproduce with two bottom tabs, distinguish Kit collapse from Minimize Group and check single-title, resized and restored layouts.
- [x] 1.2 Add GPUI regressions in `workbench/rail.rs` and presentation or preference tests. Exercise real pointer and keyboard activation, switching, toggling and loss of focus. Assert one pane, active state, unchanged center bounds, split order and saved geometry on all edges.
- [x] 1.3 Unify exposed collapsed tabs with Workbench preview handling in `presentation.rs`, `rail.rs` and affected dock transitions. Keep explicit pin, group restore and Toggle Dock reversible. Test Shift+Escape, Window reveals, close, float, reload and reset. Combine a collapsed split with separately parked tabs. Check active selection before and after preview dismissal.
- [x] 1.4 Coordinate focus and activation in `workbench.rs` and the preview owner. Test child focus, nested menus, native prompt return, outside input, invalid drafts, detached and second project windows, same-pane reopen and stale callbacks. Verify unchanged history and dirty state for preview alone.

## Delivery

- [x] 2.1 Checks — Run focused `pnpm rust:ui:test rail`, affected layout and focus tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Exercise real window activation and native prompts and identify unverified platforms.
- [x] 2.2 Licensing — Confirm existing controls, fonts, dependencies and notices, with no new Node requirements or expanded helper responsibilities.
- [x] 2.3 Review — Obtain independent review of the integrated collapse paths, focus ownership and draft safety. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results, intentional differences and remaining checks in `openspec/specs/desktop-workbench/evidence.md` and update the parity inventory.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots before and after the fix at both design sizes and zooms. Inspect active controls, overlay, unchanged Score bounds, dismissal, pin and restore.
