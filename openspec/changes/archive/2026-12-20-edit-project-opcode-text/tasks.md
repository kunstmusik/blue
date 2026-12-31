## 1. Project opcode authoring

- [x] 1.1 Add the projection, identity, patch and inverse through blue-data project/opcode.rs, editing/identity.rs and operation.rs. Cover overloads, history, invalid inputs, no-op and canonical reload in native tests.
- [x] 1.2 Add the WASM and typed JS contracts under rust/crates/blue-data-wasm and rust/js. Test the new methods and malformed calls.
- [x] 1.3 Exercise XML and realtime and disk CSD against live TypeScript through rust/parity and the native example driver. Check both signature forms and whitespace.
- [x] 1.4 Verify ProjectHistory savepoints, branching, rejected and unchanged operations, and ordinary playback invalidation in apps/blue-gpui/src.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify original study provenance and unchanged dependency and notice scope.
- [x] 2.3 Review — Independently challenge the integrated history, targeting, runtime and binding behavior. Resolve findings and repeat checks.
- [x] 2.4 Evidence — Record outcomes and limits in `openspec/specs/project-editing/evidence.md`.
