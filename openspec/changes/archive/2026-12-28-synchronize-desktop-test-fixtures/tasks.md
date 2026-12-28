## 1. Deterministic desktop tests

- [x] 1.1 Coordinate the two lock tests at actual contention. Use a smaller window fixture for direct dialog tests, retaining the Workbench for real project, dispatch and insertion scenarios.
- [x] 1.2 Exercise lock contention and failure, draft focus and cancellation. Compare repeated focused cases and keep the 100-cycle zoom, termination and audio coverage.

## Delivery

- [x] 2.1 Checks — Run the affected checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check actual dependencies, helper code and packaging against the design.
- [x] 2.3 Review — Resolve independent adversarial review findings and rerun affected checks.
- [x] 2.4 Evidence — Record measurements, coverage and limitations in `openspec/specs/rust-development/evidence.md`.
