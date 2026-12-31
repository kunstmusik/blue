## 1. Implementation

- [x] 1.1 Extend typed Mixer operations and exercise local caller and ownership validation in rust/crates/blue-data.
- [x] 1.2 Exercise native and WASM operations, XML and CSD against live TypeScript in rust/parity.
- [x] 1.3 Reuse the UDO panel in apps/blue-gpui/src/workbench/effects. Test draft cancellation, publication, undo, reopen and offline gain.

- [x] 1.4 Extend the assignment alias checks to detect an effect-local UDO call redirected by a newly equivalent instrument body during the downstream merge.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of Master Gain pre and post UDOs at both zoom levels.
