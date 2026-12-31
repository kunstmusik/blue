## 1. Owner transitions

- [x] 1.1 Integrate the library decision into workbench/files/close.rs and Revert in workbench/files.rs. Test cancellation, stale answers and independent project decisions.
- [x] 1.2 Coordinate active and parked drafts in workbench/library_item. Test successful saves, partial failure, conflicts and in-flight writes with disposable profiles.

## Delivery

- [x] 2.1 Checks — Run focused GPUI tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check existing desktop terms and unchanged dependencies and notices.
- [x] 2.3 Review — Independently review ownership, cancellation, failure, platform behavior and unchanged Node and helper boundaries. Rerun affected tests.
- [x] 2.4 Evidence — Record verification and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the native decision and record differences.
