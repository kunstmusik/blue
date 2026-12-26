## Implementation

- [ ] 1.1 Trace allocation and event order in the TypeScript sources in design.md. Pin a failing controlled fixture and a working single-placement baseline before changing render.rs.
- [ ] 1.2 Extend rust/parity/machines10.mjs, rust/parity/score4.mjs and rust/crates/blue-data/tests/live_machine_plan.rs. Reproduce a_repeated_both_machine_with_parameters_still_needs_audio_output and update its expectation for supported self-repeat. Test direct and parent repetition separately, retaining a negative combined-transform case. Compare repeated and classic repeat events with one manual control and one automated ramp, partial and fully clipped repeats, linked and copied siblings, release tails, empty input and expansion limits. Verify original and canonical reload in both CSD profiles.
- [ ] 1.3 Implement occurrence scheduling only for verified paths, with no global relaxation of repeated or envelope_allowed. Exercise paced silent playback in apps/blue-gpui/src/engine/live.rs and measure offline PCM for onset, both outputs, automation restart and tail isolation. Verify stop/replay and a stale control reply. Recheck Machine Test and the existing lane selection, cursor and point cancellation tests.
- [ ] 1.4 Compare existing Machine automation captures with packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/SoundAutomationPanel.tsx at 19808f0b5. Confirm selected and background lanes, cursor, point cancellation and the documented numeric controls. Record any outstanding presentation gap separately.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify` with native, Node WASM and Chromium against live TypeScript, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [ ] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [ ] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
