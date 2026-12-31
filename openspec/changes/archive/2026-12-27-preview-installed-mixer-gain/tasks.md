## 1. Host preview

- [x] 1.1 Confirm ordered writes across adoptions and rollback in the native engine. Add focused regression coverage.
- [x] 1.2 Implement an owner-scoped handle and checked delivery in blue-host. Verify stale and malformed cases.
- [x] 1.3 Check cancellation, commitment and owner turnover with controlled silent stereo capture.

## Delivery

- [x] 2.1 Checks — Run targeted native and host checks, `pnpm rust:verify`, desktop integration checks, `pnpm spec:check` and whitespace validation.
- [x] 2.2 Licensing — Check native and Rust ownership, dependencies, notices and packaging.
- [x] 2.3 Review — Independently challenge callback behavior, rollback, stale replies, Node boundaries, binding identity and capture evidence. Resolve findings and retest.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, the gesture matrix and the parity inventory.
