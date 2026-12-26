## Implementation

Extend apps/blue-gpui/src/workbench/files_test.rs around ProjectFile in apps/blue-gpui/src/project/file.rs.

- [x] 1.1 Record the running Electron baseline for competing saves and draft recovery in design.md before implementation.
- [x] 1.2 Save a competing edit after staging and before final comparison. Check competing bytes, staging cleanup, dirty state, undo and recovery by Save As. Inject staging failure and retry.
- [x] 1.3 Exercise two dirty windows, detached draft, quit, cancelled prompt, failed save and successful retry. Deliver late picker replies to a closed owner and verify surviving project bytes and history.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready exercise-competing-save-recovery` before archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states.
