## 1. Settled replay

- [x] 1.1 Recognize the exact adjacent removal inverse and forward operation in `rust/crates/blue-data/src/project/mixer/`. Test stale branches and unchanged identities.
- [x] 1.2 Verify confirmed owners and settlement for each new projection in `apps/blue-gpui/src/engine/live/mixer/`.
- [x] 1.3 Check real Undo and Redo during silent playback, signal order, interruption and project reload.

## Delivery

- [x] 2.1 Checks — Run focused tests, silent playback, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify Rust scope and unchanged dependency and notice obligations.
- [x] 2.3 Review — Independently challenge history authority, stale handoffs, guard ordering, signal measurement and Node boundaries. Fix findings and retest.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, gesture matrix and parity inventory.
- [x] 2.5 Visual — Compare the unchanged status row against matched Electron and GPUI captures. Report capture scope separately from the new tests.
