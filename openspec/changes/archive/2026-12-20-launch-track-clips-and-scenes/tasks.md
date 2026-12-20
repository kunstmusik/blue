## 1. Implementation

- [x] 1.1 Capture the Electron behavior and visual reference for clip and scene launch.
- [x] 1.2 Launch supported pitched clips or scenes, stop one Track or all Clips, and show pending and applied changes using the negotiated shared engine. Respect quantization, loop and one-shot behavior.
- [x] 1.3 Compile a fixed synth graph from committed data. Keep the one engine owner in Player. Validate revision, run, Track and instance receipts. Keep work off the UI thread. Block unsupported material with a diagnostic and keep existing Score playback available.
- [x] 1.4 Verify timing and owner transitions with the real engine, including cancellation and replay.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences.
