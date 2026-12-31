## 1. Playback tests

- [x] 1.1 Extend the desktop Workbench `clips/session/routes/saved/boot.rs` mixed Send tests. Check both manual taps, authored gain, held phase, confirmation order, no extra attacks and Undo to clean.
- [x] 1.2 Extend the engine launcher `launcher/tests.rs` repeat checks for GenericScore, Machine and Piano Roll. Reject mistimed edits, missing or doubled samples and changes to continuing parts.

## Delivery

- [x] 2.1 Checks — Run the opt-in paced null tests serially, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Distinguish platform and physical coverage.
- [x] 2.2 Licensing — Verify the original GPL test and documentation scope and unchanged notices.
- [x] 2.3 Review — Obtain independent adversarial review of timing, failure detection, cleanup, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` with measured coverage and limits.
