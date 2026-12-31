## 1. Independent placement

- [x] 1.1 Prove a single disjoint paste and project the independent view in `rust/crates/blue-data/src/project/mixer/dependency.rs`. Preserve existing removal and correction order without an independent edit.
- [x] 1.2 Test identities, slots, replay, rejection, projection guards and unchanged authored state in `dependency/tests.rs`.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:test --lib project::mixer::dependency`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Identify skipped checks.
- [x] 2.2 Licensing — Check original Rust work, notices and unchanged packaging and dependencies.
- [x] 2.3 Review — Independently review projection identities, branch and receipt boundaries, unchanged Node and helper scope, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and remaining host checks in `openspec/specs/project-editing/evidence.md`.
