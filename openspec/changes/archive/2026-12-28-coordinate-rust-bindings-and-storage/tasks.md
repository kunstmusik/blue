## 1. Compatibility

- [x] 1.1 Refresh rust/crates/blue-host and blue-data-wasm dependencies, rebuild matching CLI, verify both locked graphs.
- [x] 1.2 Check SQLite interoperability, backup, search, random byte call sites and native/WASM parity.
- [x] 1.3 Run full portable and desktop verification on the final graphs.

## Delivery

- [x] 2.1 Checks — Run the relevant focused suites, `pnpm rust:licenses`, `pnpm spec:check` and `git diff --check`. Run full desktop and portable verification at integration.
- [x] 2.2 Licensing — Reconcile both Cargo inventories and packaged notices with the design.
- [x] 2.3 Review — Independently review the integrated changes, check for new Node requirements or helper responsibilities and rerun checks for corrections.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/rust-development/evidence.md`.
