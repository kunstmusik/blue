## 1. Ordered operation and history

- [x] 1.1 Compare project-only Electron validation and ordered insertion with Rust effect and Send transfers. Add mixed, repeated and rejected group cases to the portable tests.
- [x] 1.2 Implement the typed operation under blue-data project/mixer, shared reservations, one atomic allocation and private replay. Cover exhaustion, stale anchors, routing, automation, exact identities, retention, savepoints and branching. Verify project/operation/live.rs classification.
- [x] 1.3 Cover existing WASM submit and JS transfer methods, add types and documentation in rust/js and test malformed and valid inputs. Compare mixed order, canonical reload and CSD with live TypeScript where applicable.

## Delivery

- [x] 2.1 Checks — Run focused portable and JS tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results.
- [x] 2.2 Licensing — Confirm existing license scopes, notices, dependency and packaging inventories remain correct.
- [x] 2.3 Review — Resolve independent adversarial findings on provenance, partial publication, allocator reuse, history authority, wire validation and any new Node requirement or helper responsibility. Rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, the gesture matrix, parity inventory and roadmap. Separate typed comparison evidence from remaining UI and live publication work.
