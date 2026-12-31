## Implementation

- [x] 1.1 Wake the offline worker on accepted cancellation and preserve the publication gate.
- [x] 1.2 Cover wait ordering, cancellation isolation, child retirement and publication.
- [x] 1.3 Compare actual Cancel dispatch and observed child retirement on the original workload.
- [x] 1.4 Verify timely Unix offline progress delivery and shutdown with an idle writer. Repeat the comparisons after the wake-only series.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and whitespace checks.
- [x] 2.2 Licensing — Verify original code and unchanged notices.
- [x] 2.3 Review — Resolve independent review findings on the integrated change and repeat affected checks.
- [x] 2.4 Evidence — Record results in `openspec/specs/host-execution/evidence.md` and `openspec/specs/rust-development/evidence.md`.
