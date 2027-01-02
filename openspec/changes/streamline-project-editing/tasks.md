## 1. Phase 426 — Confirmed audio state

- [x] 1.1 Player and workbench audio controls — hide unconfirmed and unchanged controls and verify changed, pending, failed, reverted and stopped states.

## 2. Phase 427 — Shared project editors

- [ ] 2.1 ProjectEditor and Workbench — group edits and settle across target changes, save, close, playback and history.
- [ ] 2.2 Score properties — retain editing and guard concurrent and invalid updates. Verify selection and undo.

## 3. Phase 428 — Inline editing and commands

- [ ] 3.1 Workbench editors and menus — retire ordinary draft actions, retain modal decisions and update guidance and manual tests.

## Delivery

- [ ] 4.1 Checks — Run affected tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [ ] 4.2 Licensing — Recheck dependencies, asset provenance and inventory.
- [ ] 4.3 Review — Independently review each phase including stale callbacks, failure, focus, history, audio and Node helper boundaries. Resolve findings and repeat checks.
- [ ] 4.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 4.5 Visual — Compare matched Electron and GPUI screenshots for the changed editor states and record intentional differences.
