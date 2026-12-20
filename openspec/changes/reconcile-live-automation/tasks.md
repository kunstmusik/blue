# Tasks

## 1. Reconcile committed definitions

- [ ] 1.1 Refresh Electron Score Single Line and Multi Line baseline for stopped and playing edit, Undo and any surfaced deferral at standard and constrained sizes before implementation. Confirm the ordinary bridge and shared playback differences against source.
- [ ] 1.2 In GPUI `project.rs`, the ProjectSession change routing and `engine.rs`, admit compatible automation-only changes from commit, undo and redo using the existing history. Test no-op, color or selection, unchanged sonic ownership, cancellation, pending startup and structural/timing invalidation.
- [ ] 1.3 In the Player server adapter, build proposals from the current run's binding table and exact resolution through one worker queue. Verify a single update and an atomic same-kind batch on the engine. Test out-of-budget or unsupported mixed changes, transitions across the installed-definition threshold, invalid or missing bindings, manual locks and close. Reproduce a lost equal-point-count update reply plus a delayed original request. Verify metadata-only list responses cannot confirm it, conflicting writes stay blocked and the old run is safely retired before replay.
- [ ] 1.4 In the Score Workbench, existing controls and Output, expose deferred and failed delivery. Test that authority is retained while a curve might still sound, failed or deferred edits save and undo, and explicit replay reconciles the latest authored state.

## 2. Audible continuity

- [ ] 2.1 With a paced supported engine and deterministic tone, change an already active gain curve and a compatible multi-line group during playback. Capture a PCM or calibrated real-signal trace through commit, undo and redo, with unchanged run, cursor and note activation. Include nonzero startup and tempo-relative playback. Verify the next-note rule separately for admitted owner policies, with a held-voice negative control and a changed next note, or verify explicit replay. In `workbench/mixer/meters.rs`, verify stable meter attribution through compatible commit, undo and redo and clearing on topology change. Confirm a qualified repeat re-seeds the latest confirmed state without executing scripts or adopting deferred definitions.
- [ ] 2.2 Drive one mixed unqualified change and a rejected update while sounding. Verify no partial deliberate update, replay guidance, old sound while deferred and correct sound after explicit replay and reload. Compare independently rendered current project output where applicable.

## Delivery

- [ ] 3.1 Checks — Run focused history, Player and server cases, `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Run `pnpm rust:verify` for affected model/binding changes. Keep device and paced PCM checks separate from ordinary CI.
- [ ] 3.2 Licensing — Check retained native engine/client terms and original GPUI implementation scope. Recheck inventory and distribution if dependencies change.
- [ ] 3.3 Review — Independently review audible revisions, atomic batch admission, old authority, transport continuity, stale callbacks and exact inverse/redo behavior. Resolve findings and rerun affected checks.
- [ ] 3.4 Evidence — Record verification and limits in `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md`.
- [ ] 3.5 Visual — Compare matched Electron and GPUI screenshots of Score modes and playhead in stopped, applied and deferred states. Record sizing, zoom, theme and any GPUI-specific status treatment. Keep audio receipts and samples separate.
