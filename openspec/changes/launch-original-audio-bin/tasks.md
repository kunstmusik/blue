## Implementation

Use runtime/launcher.rs for the bin descriptor, blue-host/src/engine/shared/wire.rs for reader encoding and engine/server/launcher.rs for transport.

- [ ] 1.1 Prove the current named refusal and validate reader support using controlled wire fixtures, missing feature, malformed count and over-budget cases before extending admission.
- [ ] 1.2 Add the descriptor, authorized host preparation and Player binding. Test Check Playback, missing grant, alias, symlink escape, malformed WAV, cancellation, replacement, engine loss, late receipt, repeated Stop and recovery without altering saved paths.
- [ ] 1.3 Compare paced-null onset, stereo channels, duration, end silence and replay against offline PCM for the same excerpt. Check track stop, reader cleanup, edits during playback and lack of regression in synth-only launch.

- [ ] 1.4 Compile a prepared reader target in the startup CSD as in runtime/track_media.rs. Install the authorized media before publishing in unix/clips.rs. Verify a missing declaration, a synth target or a missing install acknowledgement refuses the launch and cleans up the reader, including after Stop and replay.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [ ] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready launch-original-audio-bin` before sync and archive.
