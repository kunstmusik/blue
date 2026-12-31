# Phase 41 tasks

## 1. Implementation

- [x] 1.1 Model owner — Add validated assignment operations, dependency checks and key lifecycle under `rust/crates/blue-data/src/project/instrument` and `editing/identity.rs`. Test undo, redo and rejection on native projects.
- [x] 1.2 Integration owner — Extend `project/editing.rs`, `project/operation.rs`, the façade and desktop history for the typed changes and atomic GenericInstrument fields.
- [x] 1.3 Bindings owner — Exercise strict WASM and JS entry points under `rust/crates/blue-data-wasm`, `rust/js` and `rust/parity`, including live XML, reload and CSD differentials through the native example and both WASM targets.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`. Run `pnpm rust:verify`, the desktop dependency inventory, `pnpm test` and `pnpm lint`. Verify invalid, unchanged and branching edits, generated CSD and XML reload.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge identity, validation, dependency checks, history, failure paths and the public wire format. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/project-editing/evidence.md`.
