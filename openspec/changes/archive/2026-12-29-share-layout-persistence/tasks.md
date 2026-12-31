## 1. Desktop storage

- [x] 1.1 Extract bounded reads, atomic publication and coalescing into apps/blue/src/layout_storage.rs. Keep separate owners in window_layout/storage.rs and workbench/preferences/storage.rs.
- [x] 1.2 Exercise competing profiles during publication, failure recovery, poison, independent shutdown and quit drains in desktop storage tests.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test layout_storage`, `pnpm rust:ui:test window_layout`, `pnpm rust:ui:test workbench::preferences`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original desktop scope and unchanged dependencies and notices.
- [x] 2.3 Review — Independently check ordering, failure reporting, close and poison paths and absence of new Node requirements or expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record coverage and limits in `openspec/specs/rust-development/evidence.md`.
