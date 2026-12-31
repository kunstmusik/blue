## Implementation

- [x] 1.1 Select the existing Windows PowerShell descendant case in .github/workflows/desktop-checks.yml and require its named passing result.
- [x] 1.2 Add workflow regression coverage in scripts/validate-release-workflows.test.mjs for lost selection, skipped execution and failures.

## Delivery

- [x] 2.1 Checks — Run the workflow tests, Unix timeout and inherited pipe cases, `pnpm test:governance`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Keep actual Windows execution separate.
- [x] 2.2 Licensing — Confirm no change to dependencies, provenance, grants or bundled files.
- [x] 2.3 Review — Obtain independent adversarial review of the integrated workflow and guards. Resolve findings and repeat the checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` and `platforms.md` with results and the next Windows run.
