## Implementation

- [x] 1.1 Inspect packages/blue-app/src/renderer/components/track-instrument-editor/TrackInstrumentEditorPage.tsx and capture the reference states in design.md before implementation.
- [x] 1.2 Hold a SysEx chooser open across a same-name replacement, undo back to apparently identical contents and complete the old request. Repeat after closing and reopening the frame. Verify no mutation, stale focus or lost redo.
- [x] 1.3 If controlled replies demonstrate a stale update, fence the affected chooser or prompt in track_instrument.rs and sysex.rs. Preserve existing valid rebinds and focus restoration.
- [x] 1.4 Exercise GenericInstrument text close Cancel, Apply and Discard with a competing draft. Check successful BlueX7 import after replacement, independent sibling, undo/redo, XML reload and generated instrument. Leave code replacement during a run to 206.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
