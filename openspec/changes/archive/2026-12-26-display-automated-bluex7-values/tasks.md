## Implementation

- [x] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueX7Editor.tsx and capture the reference states in design.md before implementation.
- [x] 1.2 Prove the observation path first with a simulated run, missing value, automation toggled mid-pass, sibling selection and replay with delayed old replies. Verify automated controls remain locked and samples never alter XML, history, dirty state or Score rebuild counts.
- [x] 1.3 Implement the bounded read in blue-host engine.rs and the transport worker. Test unsupported capabilities, staged-only channels, read failure, timeout, cancellation and delayed replies. Verify a subsequent command and Stop still succeed without queue starvation.
- [x] 1.4 Bind blue_x7.rs to the current Player observation for the selected operator. Subscribe and retire with the editor and pass. Keep the saved value intact and invalidate only the affected display.
- [x] 1.5 Extend workbench/docking_test/server_playback/blue_x7.rs with opt-in paced silent-engine evidence at two stable plateaus, proof of channel export after confirmed pass start using live values distinct from staging, independent channel observations and editor readings. Distinguish live level from next-note fields and compare the existing held-note control case. Record failure and cleanup.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
