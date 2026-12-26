## Implementation

- [x] 1.1 Trace allocation and event order in the TypeScript sources in design.md. Pin a failing controlled fixture and a working single-placement baseline before changing render.rs.
- [x] 1.2 Use rust/parity/machines10.mjs and rust/crates/blue-data/tests/live_machine_plan.rs with two same-name rows, sparse steps, adjacent overlapping events, empty storage, mute and solo, edited step length and a nonzero saved source start. Reproduce both failures in a_pattern_row_machine_with_parameters_does_not_compile, then require successful plans and playback CSD for both qualified modes. Compare Audio and Both with manual and automated controls against live TypeScript before and after canonical reload.
- [x] 1.3 Implement scheduling for eligible active steps, retaining explicit errors for unverified combinations. Check both CSD profiles, the interactive plan, stop/replay and offline PCM for a silent gap, independent overlapping ramps and clipped onset. Confirm step length undo changes timing back without editing the source.

- [x] 1.4 Test two simultaneously active same-name rows with distinct values and recurring overlapping steps for each mode. Resolve every compiled occurrence to its authored source, never a temporary clone address. Check private channel separation, repeat after row reorder and reload, and prove no editor binding or manual update reaches these voices. Keep a negative test for unsupported transforms.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify` with native, Node WASM and Chromium against live TypeScript, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
