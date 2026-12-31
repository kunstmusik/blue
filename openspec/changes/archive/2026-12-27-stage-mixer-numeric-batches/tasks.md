## 1. Numeric staging

- [x] 1.1 Validate bounded numeric batches and preserve ordinal-zero encoding in blue-host.
- [x] 1.2 Stage all writes under a single fence and handle cancellation, supersession and inconsistent replies.
- [x] 1.3 Verify transport ordering and refusal of the second write, recovery and the existing silent gain tests.

## Delivery

- [x] 2.1 Checks — Run focused host tests, the affected native and desktop checks, `pnpm rust:verify`, `pnpm spec:check` and whitespace validation.
- [x] 2.2 Licensing — Verify original Rust and unchanged dependency and notice scope.
- [x] 2.3 Review — Independently challenge atomicity, ownership, rejection, live behavior, Node boundaries and evidence. Fix findings and retest.
- [x] 2.4 Evidence — Record the verified boundary in `openspec/specs/host-execution/evidence.md`, parity inventory and gesture matrix.
