## 1. Correct the excluded effect

- [x] 1.1 Verify the removal baseline and reproduce the unsupported correction through typed history. Compare the Electron recovery sequence.
- [x] 1.2 Extend `apps/blue-gpui/src/engine/live/mixer/dependency.rs` and the existing delivery path to validate every stage and revoke stale authority. Test known refusals, missing receipts, cancellation, ownership, ordering and both resolution paths.
- [x] 1.3 Exercise `apps/blue-gpui/src/workbench/mixer_test/live_delay/occupied/` on the private engine. Check stereo timing, continuity, Undo, Redo and fresh disk output.

## Delivery

- [x] 2.1 Checks — Run the dependent placement tests, scripted host checks, explicit silent tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Record limitations.
- [x] 2.2 Licensing — Check original code, unchanged dependencies, notices and distribution.
- [x] 2.3 Review — Resolve independent adversarial review on release order, admission, ownership, failure and cancellation. Review Node and helper boundaries and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, roadmap, gesture matrix and parity inventory. Distinguish typed history, scripted receipts and captured audio.
