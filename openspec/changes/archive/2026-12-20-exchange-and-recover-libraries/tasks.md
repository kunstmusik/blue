## 1. Implementation

- [x] 1.1 Review Electron and capture reference screens for review, export, stale save and recovery.
- [x] 1.2 Implement typed import review and apply, protected export and recovery using shared storage services.
- [x] 1.3 Wire desktop menu actions, confirmation, error and draft recovery states.
- [x] 1.4 Test external changes, malformed inputs, concurrent clients, cancellation, preservation of original files, retry and reopen.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm rust:libraries:test`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots for exchange, conflict and recovery, including constrained presentation.
