## 1. Verify the Windows commands

- [x] 1.1 Provision Windows portable dependencies and require the existing launcher to complete a frozen portable check.
- [x] 1.2 Add focused rebuild diagnostics without weakening the exact desktop pass or revealing private values.
- [x] 1.3 Test workflow regressions, missing evidence and failed commands.

## Delivery

- [x] 2.1 Checks — Run `pnpm verify:release-workflows`, the workflow validator tests, governance, lint, `pnpm spec:check` and `git diff --check`. Separate local command checks from hosted Windows execution.
- [x] 2.2 Licensing — Verify unchanged dependencies and distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of provisioning, reporting and failure paths. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` and the roadmap with the scope and pending Windows execution.
