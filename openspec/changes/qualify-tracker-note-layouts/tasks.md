## Implementation

- [ ] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/TrackerScoreObjectEditor.tsx and capture the reference states in design.md before implementation.
- [ ] 1.2 Record paired events for US and a second layout such as German QWERTZ, including swapped Y/Z positions, shifted punctuation, octave commands, OFF and Space. Extend tracker/columns/tests.rs or adjacent keyboard tests with observed input. Verify cell focus, dirty field, composition, AltGr, detached window and key-repeat behavior.
- [ ] 1.3 Correct proven key translation or composition routing defects in tracker/keyboard.rs at the focused grid boundary. Keep numeric editing and shortcuts independent.
- [ ] 1.4 Compare pitch values and cursor advance after undo, redo and reopen. Reuse the Phase 136 controlled audio fixture when note mapping changes. Distinguish simulated keys from physical keyboard checks per OS. Leave untested layout claims open.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [ ] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [ ] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
