# Phase 52 tasks

## 1. Implementation

- [x] 1.1 Give mixer chains a detached, ordered projection and document-local keys for inserts in `project/mixer` and the identity index. Keep sends and effects interleaved.
- [x] 1.2 Use revision-bound mixer patches to enable the mixer, toggle entries, move an entry within one channel and guard removal. Verify one-step history, branch safety, automation references and no-ops.
- [x] 1.3 Expose the same data and commands in `blue-data-wasm` and `rust/js`. Exercise the two Gain instances and a mixed chain against live TypeScript in `rust/parity`.

## Delivery

- [x] 2.1 Checks — Run focused Rust tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint` and the locked desktop checks. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify source and notice boundaries.
- [x] 2.3 Review — Adversarially review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/project-editing/evidence.md`.
