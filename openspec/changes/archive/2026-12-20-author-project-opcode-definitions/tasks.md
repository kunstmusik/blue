## 1. Implementation

- [x] 1.1 Implement portable definition and list edits, inverse replay and guards under rust/crates/blue-data.
- [x] 1.2 Verify typed JS, WASM and native parity against the live TypeScript XML and CSD reference.
- [x] 1.3 Implement GPUI list, splitter and signature interactions. Verify dirty state, focus, cancellation, stale callbacks, save and replay.

## Delivery

- [x] 2.1 Checks — Run focused suites, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the UDO workspace and menu at both viewport sizes.
