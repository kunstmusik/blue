## 1. Reference

- [x] 1.1 Record the Electron Libraries baseline in design.md. Reproduce a drag before the first item read completes and distinguish it from an incompatible destination.

## 2. Implement and verify

- [x] 2.1 Libraries owner guards hover and explicit Copy separately in libraries.rs and libraries/organization.rs. Show progress and failure in libraries/view.rs. Verify menu and keyboard Copy, Escape, a competing clipboard operation and an unavailable payload.
- [x] 2.2 Transfer owner resolves drag feedback once in library_transfer.rs. Check source lifetime, hidden and moved panes, invalidated rows, pending drafts and compatible destinations before publication. Preserve existing project drag callers and independent copies.
- [x] 2.3 Exercise delayed and reversed replies in libraries/tests/drag.rs using disposable storage. Check a return to the same row, refresh, failure, cancellation, a newer Copy and a draft begun mid-drag. Verify no stale insertion or fallback to older content. Recheck an accepted transfer and project undo and redo using existing destination tests.

## Delivery

- [x] 3.1 Checks — Run focused `pnpm rust:ui:test` transfer and destination checks, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files and exercise the visible workflow.
- [x] 3.2 Licensing — Confirm original work, existing notices and unchanged dependency and packaging scope.
- [x] 3.3 Review — Independently challenge hidden sources, reordered reads, cancellation, stale drops, same-panel borrowing, draft changes and clipboard ownership. Check for new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md. Separate direct handler tests, simulated input, actual pointer checks and outstanding platform coverage.
- [x] 3.5 Visual — Compare matched Electron and GPUI captures at normal and constrained sizes. Check viewport, scale, zoom, theme, row and menu geometry, icons, typography, focus, colors, control states and feedback. Record differences and missing comparisons.
