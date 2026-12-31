## 1. Establish the baseline

- [x] 1.1 Record the running Electron baseline in design.md before visible implementation. Reproduce automatic commit, Undo and Redo replacement in workbench/docking_test/server_playback/scheduled.rs and identify BSB, Track, Machine, MCP and unsupported pass coverage.

## 2. Implement and verify

- [x] 2.1 Host owner tests exact candidate retries after refusal, stale and conflicting revisions, note move before Apply, metering, held attacks and initialization rollback in blue-host. Preserve ownership and Score fences and test any narrow admission change.
- [x] 2.2 Playback owner replaces implicit publication with explicit ordered admission in engine/live.rs and engine/server/scheduled.rs. Prove ordinary Apply, Save, Undo, Redo and remote edits send zero body commands. Verify catch-up, no duplicates, same-revision Apply, paused and retired passes, actual adoption after cancellation, rollback, unknown outcomes, immediate controls and Track regressions.
- [x] 2.3 Editor owner wires the Orchestra body action, status and focused shortcut to matching draft settlement. Exercise Generic and fixed-control BSB, local and project undo, save to clean while Modified, undo to sounding text, branch, IME, completion, invalid code, failure and correction, later typing, selection, replacement, detached and reopened editors and two windows. Check no extra history and no claim of sound on an unsupported pass.
- [x] 2.4 Integration owner revises apply_orchestra_draft_and_travel_without_restarting. On an explicitly enabled managed engine with paced null PCM, use the rendered Apply to Audio control on scheduled-piano-roll.blue. Measure held voice continuity and later pitch before and after explicit action, definitive refusal, recovery and Stop/replay. Recheck scheduled_score.rs Generic and BSB PCM coverage. Keep audible and device claims separate. Exercise ordinary deterministic request and stale-result tests without audio.

## Delivery

- [x] 3.1 Checks — Run focused host tests and `pnpm rust:ui:test`, then `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [x] 3.2 Licensing — Verify fixture, component scope, dependencies, notices and packaging against design.
- [x] 3.3 Review — Independently challenge implicit source publication, host revision fences, stale callbacks, rollback, conditional controls, competing drafts, new Node dependencies and expanded helper responsibilities. Resolve findings and repeat affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md`, apps/blue-gpui/README.md, openspec/electron-parity.md and openspec/roadmap.md with verified scope and open checks.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots at the same project state, viewport, scale, theme and zoom. Record focus, shortcut, control order, typography, placement, disabled and failure states, intentional differences and missing platforms.
