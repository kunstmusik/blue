## Implementation

- [x] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx and capture the reference states in design.md before implementation.
- [x] 1.2 In timeline/tests/layer_selection_tests.rs compare plain, Shift, right, double and keyboard actions. Exercise the name, free header space, M/S, automation, resize grip and instrument button. Verify inline-input behavior against Electron and no duplicate focus updates.
- [x] 1.3 Separate Track background focus from child control capture in timeline.rs and layer_controls. Leave layer selection and held-note release with their current owners.
- [x] 1.4 Use synthetic MIDI note-on, change focus, then note-off. Verify the original voice releases, the next note reaches the new Track and removal, undo, frame moves and stale callbacks cannot redirect events. Record physical MIDI separately.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
