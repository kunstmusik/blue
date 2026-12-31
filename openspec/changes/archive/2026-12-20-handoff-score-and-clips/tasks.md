## 1. Implementation

- [x] 1.1 Capture the Electron behavior and visual reference for score and clips handoff.
- [x] 1.2 Launch over a playing Score and return to Score at the running position. Support starting from Clips and joining the Score on the same owner. Verify cancellation, replay and explicit failure.
- [x] 1.3 Use the same compiled revision for eligible fixed synth events and Clips. Apply commands through the existing shared transport and require native proof of active sources. Preserve ordinary playback for unsupported graphs before publication. Distinguish Track Stop from Return and end the session on project Stop.
- [x] 1.4 Verify timing and owner transitions with the real engine, including cancellation and replay.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences.
