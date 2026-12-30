## 1. Disposable comparison

- [x] 1.1 Measure the unchanged desktop in a clean export. Trial the history, retention and meter modules under `apps/blue/session-trial` only in that export and check the isolated dependency graph.
- [x] 1.2 Compare linked builds, focused tests, meter and unrelated zoom edits, downstream links, executable sizes and verification. Match full and ignored discovery by name and account for changed visibility, fixtures and test hooks.

## Delivery

- [x] 2.1 Checks — Run `node rust/toolchain.mjs gpui test --locked -- --list --format terse`, repeat with `--ignored`, and run `node rust/dev.mjs ui-verify` in both configurations. Run `pnpm spec:check` and `git diff --check` in the checkout.
- [x] 2.2 Licensing — Check dependency provenance, unchanged distribution and notice scope, and absence of new Node requirements or helper duties.
- [x] 2.3 Review — Independently review discovery, history rejection, invalid meter readings, feature selection, measurement comparability and isolation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record measurements, limitations and recommendation in `openspec/specs/rust-development/evidence.md`. Verify no trial source or build changes land.
