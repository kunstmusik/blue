## 1. Submitted effect refusal

- [x] 1.1 Exercise failed and unsupported submissions in `rust/crates/blue-host/src/engine/unix/tests/routing/paste.rs`.
- [x] 1.2 Check wire traffic, surviving controls, dependent and disjoint images, ordered Undo, exact restoration and peer teardown.

## Delivery

- [x] 2.1 Checks — Run scripted routing with pinned libzmq, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original tests only and unchanged assets, dependencies and packaging.
- [x] 2.3 Review — Independently review traffic, authority, teardown and unchanged Node boundaries. Address findings and repeat affected checks.
- [x] 2.4 Evidence — Record results, platform limits and real-engine follow-ups in `openspec/specs/host-execution/evidence.md`.
