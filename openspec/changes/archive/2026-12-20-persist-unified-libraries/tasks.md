## 1. Implementation

- [x] 1.1 Share startup, repository operations and migration coordination in the two hosts. Preserve existing Electron behavior for ordinary launches.
- [x] 1.2 Implement a bounded native client, typed operations, isolated startup overrides and explicit shutdown. Keep I/O off the UI thread.
- [x] 1.3 Build a self-contained storage helper, check licensing and document discovery and standalone use.
- [x] 1.4 Verify disposable profile sharing, version upgrades, Machine metadata, Java migration, unsupported rows, stale writes, contention and rollback.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, the isolated storage and interoperability tests, `pnpm --filter @blue/app build:main`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
