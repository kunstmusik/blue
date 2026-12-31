## 1. Ordered publication

- [x] 1.1 Confirm the portable witness and reproduce the failure through `rust/crates/blue-host/tests/live_mixer_routing/dynamic/cold.rs` using Electron’s two-Send Score and five actions.
- [x] 1.2 Update `rust/crates/blue-host/src/engine/unix/mixer/routing.rs` and its transition helpers. Check physical owners and rows in both directions before allocation. Reuse the existing ordered builder, settlement, publication and receipt recovery.
- [x] 1.3 Exercise exact and mismatched receipts, bypassed owners without tokens, stale controls and meters, gate-only fallback, rapid Undo, capacity and compiler refusal, cancellation, stop and stale runs. Include altered survivors and unrelated movement. Keep the shared delay regression cases.
- [x] 1.4 Capture stereo output across the five settled revisions and repeated Undo and Redo. Compare the stock timing reference, fresh restoration and surviving memory. Check no retrigger, replay from saved state and no leaked child. Record simulation and actual audio separately.

## Delivery

- [x] 2.1 Checks — Run focused host and model tests, guarded silent engine captures, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Distinguish OS builds, runtime and unrun physical checks.
- [x] 2.2 Licensing — Confirm original code, unchanged dependencies, notices and bundle contents.
- [x] 2.3 Review — Resolve independent adversarial findings on partial publication, stale receipts, resource ownership, cancellation and new Node requirements or helper responsibilities. Repeat affected checks.
- [x] 2.4 Evidence — Record results and remaining limitations in `openspec/specs/host-execution/evidence.md`, the gesture matrix, roadmap and parity inventory.
