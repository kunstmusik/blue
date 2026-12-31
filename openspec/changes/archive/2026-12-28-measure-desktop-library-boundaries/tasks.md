## 1. Desktop library boundaries

- [x] 1.1 Trial an internal render command planner library in a disposable export. Compare its resolved dependencies, focused tests and downstream test and binary rebuilds with the existing application. Repeat the baseline UI edit.
- [x] 1.2 Preserve test counts and the separate portable workspace. Reject an extraction if its integration or maintenance cost outweighs the benefit for normal edits.

## Delivery

- [x] 2.1 Checks — Run the affected checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check actual dependencies, helper code and packaging against the design.
- [x] 2.3 Review — Resolve independent adversarial review findings and rerun affected checks.
- [x] 2.4 Evidence — Record measurements, coverage and limitations in `openspec/specs/rust-development/evidence.md`.
