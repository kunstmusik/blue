## 1. Verification scope and baseline

- [x] 1.1 Document focused, component, full integration and release checks in AGENTS.md and openspec/delivery.md against rust/dev.mjs and the desktop workflows.
- [x] 1.2 Measure local clean and warm builds, one-line edits, focused tests, full verification and disk use. Record inputs, repetitions, coverage and failures.
- [x] 1.3 Compare elapsed and combined runner time for existing CI runs. Identify installer and verification boundaries, cache status and incomplete observations.

## Delivery

- [x] 2.1 Checks — Run `pnpm test:governance`, `pnpm spec:check` and `git diff --check`. Cross-check the documented commands and installer coverage against their owners.
- [x] 2.2 Licensing — Confirm original documentation in the existing scope and unchanged notices and packaging.
- [x] 2.3 Review — Independently review the integrated guidance, measurements, coverage and unchanged Node requirements and helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` with reproducible observations, limitations and next comparisons.
