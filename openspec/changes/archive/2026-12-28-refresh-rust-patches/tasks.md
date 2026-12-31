## 1. Compatibility

- [x] 1.1 Refresh the selected pins and inventories with unrelated versions held stable.
- [x] 1.2 Verify conditional parsing and the native HTTP client with focused tests.

## Delivery

- [x] 2.1 Checks — Run the relevant focused suites, `pnpm rust:licenses`, `pnpm spec:check` and `git diff --check`. Run full desktop and portable verification at integration.
- [x] 2.2 Licensing — Reconcile both Cargo inventories and packaged notices with the design.
- [x] 2.3 Review — Independently review the integrated changes, check for new Node requirements or helper responsibilities and rerun checks for corrections.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/rust-development/evidence.md`.
