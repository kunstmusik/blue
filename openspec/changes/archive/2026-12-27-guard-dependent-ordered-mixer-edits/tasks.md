## 1. Dependent ordered Score edits

- [x] 1.1 Recheck the Electron cases and integrated Phase 305c tests. In `apps/blue-gpui/src/engine/live/mixer/tests/ordered/` reproduce a locally unavailable middle insert, waiting cross-strip move and dependent paste. Pin authored and confirmed keys, tap positions and Send ownership before and after explicit removal.
- [x] 1.2 In `apps/blue-gpui/src/engine/live/mixer.rs` and its playback queue verify dependency and history authority. Implement the narrow release path where needed. Check matching receipts in `rust/crates/blue-host/src/engine/unix/tests/routing/`. Cover blocked siblings, refusal at either stage, cancellation between stages, stale replies, Stop, replacement and no implicit retry. Preserve native refusal and safety closures.
- [x] 1.3 Exercise settled Undo, Redo and branching through project history. Reuse `apps/blue-gpui/src/workbench/mixer_test/live_delay/` for guarded silent capture. Compare both lanes, adoption order, independent memory, retained Master tail, unchanged transport and worker teardown.

## Delivery

- [x] 2.1 Checks — Run targeted desktop tests, scripted routing checks and explicit silent capture, then `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Record unrun targets.
- [x] 2.2 Licensing — Confirm original code, unchanged dependencies, notices, assets and distribution.
- [x] 2.3 Review — Resolve independent adversarial findings on dependency identity, history, premature publication, stale receipts, partial failure, cancellation and any new Node requirement or expanded helper responsibility. Repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, the live Mixer gesture matrix, Electron parity inventory and roadmap. Separate simulated receipts, typed history and measured PCM. Keep independent edits, correction and remaining platform checks visible.
