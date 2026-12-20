## 1. Implementation

- [x] 1.1 Implement typed import, export and insertion in rust/crates/blue-data and verify XML, source, generation, rejection and replay.
- [x] 1.2 Check public native, JS and WASM paths with live TypeScript comparisons in rust/parity.
- [x] 1.3 Add guarded file and clipboard UI and scoped editor completion in apps/blue-gpui. Verify ownership, cancellation, reload and stale replies.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the import and transfer menus at normal and constrained zoom.
