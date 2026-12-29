## 1. Developer tooling

- [x] 1.1 Add the native launcher and focused tests under `rust/`. Verify project selection, pin and argument rejection, frozen commands, working directory and failed children.
- [x] 1.2 Document usage and limitations in `rust/README.md` and add an isolated launcher mode to `scripts/rust-source-check.mjs` without changing the full default rehearsal.

## Delivery

- [x] 2.1 Checks — Run `node scripts/rust-source-check.mjs --launcher` for launcher tests, both native checks and named tests in an isolated export, then `pnpm spec:check` and `git diff --check`. Distinguish macOS evidence from other platforms.
- [x] 2.2 Licensing — Check manifests, imports, subprocesses, shipped inputs and notices against the design.
- [x] 2.3 Review — Independently review the integrated trial, confirm no new Node requirement or helper responsibility, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record commands, results, platform gaps and the trial decision in `openspec/specs/rust-development/evidence.md`.
