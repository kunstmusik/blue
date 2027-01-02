## 1. Phase 426 — Confirmed audio state

- [x] 1.1 Player and workbench audio controls — hide unconfirmed and unchanged controls and verify changed, pending, failed, reverted and stopped states.

## 2. Phase 427 — Shared project editors

- [x] 2.1 ProjectEditor and Workbench — group edits and settle across target changes, save, close, playback and history.
- [x] 2.2 Score properties — retain editing and guard concurrent and invalid updates. Verify selection and undo.
- [x] 2.3 Reproduce and fix keyboard Undo and Redo across a settled phrase edit and rename, checking focus, idle work and unrelated history. Verify Score mode styling without text underlines.
- [x] 2.4 Restore the Electron project titles, retain native edited state and automate the new, edited, cancelled close, history and saved transitions.
- [x] 2.5 Correct [focused Undo after idle settlement](../../../specs/desktop-workbench/evidence.md#focused-undo-after-idle-settlement) in Title, Global Orchestra and Global Score. One Undo should restore clean state through idle and blur. One Redo should restore the edited value. Check Author as a control and preserve local undo for uncommitted typing.

## 3. Phase 428 — Inline editing and commands

- [x] 3.1 Workbench editors and menus — retire ordinary draft actions, retain modal decisions and update guidance and manual tests.

## Delivery

- [x] 4.1 Checks — Run affected tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 4.2 Licensing — Recheck dependencies, asset provenance and inventory.
- [x] 4.3 Review — Independently review each phase including stale callbacks, failure, focus, history, audio and Node helper boundaries. Resolve findings and repeat checks.
- [x] 4.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 4.5 Visual — Compare matched Electron and GPUI screenshots for the changed editor states and record intentional differences.
