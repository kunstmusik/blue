## Implementation

Extend apps/blue-gpui/src/workbench/offline/tests/authoring.rs and the Phase 178 Welcome workflow with one disposable composition.

- [x] 1.1 Record the running Electron baseline for two-way authored composition exchange in design.md before implementation.
- [x] 1.2 Record note times, pattern steps, nesting, instrument and automation references, tempo positions and source range. Use a generated tone and explicit project audio root.
- [x] 1.3 Run Electron → GPUI → Electron and the reverse on fresh copies. Edit a step and automation point in the receiving app. Save, change a note, undo to clean, redo and undo before reopening in the origin. Compare XML and regenerated realtime and disk CSD. Explain each difference.
- [x] 1.4 Log picker substitution, typed setup, unavailable gestures and failed reopen separately. Preserve last good files on failure.
- [x] 1.5 Include a meter change, reorder a layer and group, undo and redo a note and a layer edit, then undo to the saved state. Record any blocked step, especially Electron placement in a nested PianoRoll. Keep typed setup distinct from UI actions.
- [x] 1.6 Extend the same Welcome-created composition through an authored automation lane and a project-relative Track recording. [Phase 331](../../../specs/desktop-workbench/evidence.md#phase-331-compose-with-automation-and-a-recording) verifies GPUI save, history and reopen in `compose_with_automation_and_a_track_recording`.
- [x] 1.7 Phase 332. Carry the exact project and recording bytes from 1.6 through both directions of the exchange. Report the last successful UI action and any blocked Electron step separately. Neither a fixture-based exchange nor the separate New Project study meets this combined check.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready exchange-authored-composition` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states.
