## Implementation

- [x] 1.1 Compare Electron preview cancellation and panner identity with Rust ordinary and routed playback.
- [x] 1.2 Check a competing mute invalidates the original preview and verify the reordered Room mode writer in ordinary tests.
- [x] 1.3 Measure both PCM lanes and all eight meter lanes on the paced routed pass through preview, history and output change.
- [x] 1.4 Independently measure pan modes, law, boost, mute and return level on ordinary playback with fixed routing.

## Delivery

- [x] 2.1 Checks — Run the focused desktop tests and named silent captures, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify fixture provenance, unchanged notices, permissions and dependencies.
- [x] 2.3 Review — Challenge fallback detection, meter attribution, phase timing and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record measured outcomes and limitations in `openspec/specs/desktop-workbench/evidence.md`, update the gesture matrix and Electron inventory, and distinguish hardware and combined routing and panning follow-ups.
