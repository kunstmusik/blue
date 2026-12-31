## 1. Qualify compact clocks

- [x] 1.1 Cover ordinary playback, invalid input, automation, canonical reload and import in blue-data tests. Extend rust/parity/playback4.mjs with live TypeScript generation comparisons.
- [x] 1.2 Share validated tempo points between csd/playback.rs and engine_plan.rs. Preserve independent project ruler and scheduled and override gates.
- [x] 1.3 Add a digest-pinned Score case for the package Tracker in existing_projects.rs. Check original and edited copies, Stop and replay, worker retirement and temporary disk output.

## Delivery

- [x] 2.1 Checks — Run focused engine_plan and csound_import tests, playback parity on native and both WASM targets, applicable portable and desktop verification, opt-in reviewed_tracker, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify original scope, unchanged notices and example handling.
- [x] 2.3 Review — Independently review admission, retained spelling, rejection and automation. Check for new Node requirements and helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
