## 1. Bound processor

- [x] 1.1 Qualify the manual binding in `rust/crates/blue-data/src/project/csd/live_mixer/` and isolate scalar changes from placement.
- [x] 1.2 Validate ownership, admission, update and retirement in `rust/crates/blue-host/src/engine/unix/mixer/`.
- [x] 1.3 Exercise invalid candidates and measure installation, committed gain and Undo with silent stereo capture.
- [x] 1.4 Carry committed gain changes in the desktop route comparison and verify the queue and history in `apps/blue-gpui/src/engine/live/mixer/`. Run `pnpm rust:ui:verify`.

## Delivery

- [x] 2.1 Checks — Run focused model and host checks, silent engine cases, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm existing Rust license, notices, dependency and packaging scope.
- [x] 2.3 Review — Independently challenge stale bindings, admission, publication, history, Node boundaries and signal checks. Resolve findings and repeat checks.
- [x] 2.4 Evidence — Record measured results and limits in `openspec/specs/host-execution/evidence.md` and update the parity inventory and gesture matrix.
