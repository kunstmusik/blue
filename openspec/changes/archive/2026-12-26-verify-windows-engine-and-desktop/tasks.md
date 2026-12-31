## Implementation

- [x] 1.1 Extend Windows desktop checks while preserving the existing smoke set and reporting counts.
- [x] 1.2 Configure authenticated Windows engine integration with serial test selection, result checks and teardown.
- [x] 1.3 Check workflow structure, exercise success and failure paths and record remaining Windows gates.

## Delivery

- [x] 2.1 Checks — Run `node scripts/validate-release-workflows.mjs`, `node --test scripts/validate-release-workflows.test.mjs`, `pnpm test:governance`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/rust-development/evidence.md`.
