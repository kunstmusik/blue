## 1. Optional desktop tests

- [x] 1.1 Compare a disposable desktop build with live-engine-tests and performance-tests features against the same test binary without gates. Preserve explicit runtime opt-in and hardware guards.
- [x] 1.2 Compare enabled and ignored discovery by name, measure relinking after an edit, and lint all retained combinations. Require documented commands and CI compilation before adopting any gate.

## Delivery

- [x] 2.1 Checks — Run the affected checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check actual dependencies, helper code and packaging against the design.
- [x] 2.3 Review — Resolve independent adversarial review findings and rerun affected checks.
- [x] 2.4 Evidence — Record measurements, coverage and limitations in `openspec/specs/rust-development/evidence.md`.
