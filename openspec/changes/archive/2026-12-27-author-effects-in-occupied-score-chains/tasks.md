## 1. Occupied Score creation and transfer

- [x] 1.1 Compare Electron and GPUI placements. Reuse the desktop live_delay insertion helpers and occupied fixture for Pre and Post. Check cancellation, append, row drop, Duplicate, Cut, history, selection, clipboard and reopening.
- [x] 1.2 Verify both channels through each adoption and the final tail with independent feedback state under occupied/reference. Check the oracle distinguishes wrong placement and inherited or reset state.
- [x] 1.3 Reject one-block-late processing in both channels. Use the shared disk reference to verify the fresh render after save and reopen.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test occupied_score_creation`, related live_delay and Mixer regression tests, the explicit ignored Pre/Post captures with BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check unchanged dependencies, notices, asset provenance and packaging.
- [x] 2.3 Review — Resolve independent adversarial findings on gesture fidelity, history, PCM detection, cancellation, resource cleanup and new Node requirements or helper responsibilities. Repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, live Mixer gesture matrix, roadmap and Electron parity inventory. Distinguish typed setup, simulated actions, captured audio, remaining silent-strip cases and physical checks.
