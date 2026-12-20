# Tasks

## 1. Playback compiler and host

- [ ] 1.1 In `rust/crates/blue-data/src/project/csd.rs`, the playback compiler and `rust/crates/blue-host/src/lib.rs`, prepare one Playback result with the existing project privileges. Test GPUI with authorized and missing Java and audio grants. Verify explicit JavaScript separately in `blue-host`. Cover callback order, multiple callers of the same service without repeated compilation, cancellation, effective tempo, authored and projected short curves and bindings that agree with the orchestra.
- [ ] 1.2 In `apps/blue-gpui/src/project/playback.rs` and `project/session.rs`, retain that result and the exact document, revision, directory and range of the Play request. Exercise editable Play with no grants and meters off, then test stale, failed and cancelled compilation.

## 2. Desktop Player

- [ ] 2.1 Inspect the Electron transport and Mixer at the recorded sizes before implementation. Refresh idle, playing, stopped, detached and failure baselines with the same project, zoom and state. Record any missing equivalent state in the design.
- [ ] 2.2 In `apps/blue-gpui/src/engine.rs` and Workbench Play/Stop, promote the Phase 66.5 owned server. Test pending and active Stop, rapid replay, close, competing project windows, capability failure, unexpected exit, process reaping and the distinct explicit CSD and disk paths. Verify a reconnect to an unproven endpoint receives no cleanup command and production launches strip inherited test profile and PCM capture variables.
- [ ] 2.3 In Player, engine meter reader and `workbench/transport.rs`, drive position and existing meter displays from run and pass observations. Verify cursor origin, bounds, tempo, polled equal-sequence increasing frames, rejected regressions, lost terminal PUB, malformed frames and stale pass rejection. Prove that positive progress and terminal success with zero Csound errors repeat, and that a malformed or failing Score can receive a `READ_SCORE` acknowledgement and still end with errors after positive progress without repeating. Extend native reporting if required.
- [ ] 2.4 Qualify server metering before switching. Verify paced `apps/blue-gpui/src/engine/meter_signals.rs` regressions with actual `0dbfs` 1, 8 and omitted, a single-window overload under delivery pressure, colliding return keys with independent signals and detached Mixer attribution. Add equivalent native support if the legacy PUB stream cannot preserve these readings. Verify the compatible fallback and actionable failure when requirements cannot be preserved.
- [ ] 2.5 Use the ordinary GPUI Play path with the Phase 66.5 authored gain fixture, both host-free and with an authorized host dependency. Record PCM and meter attribution, gain across a nonzero start and loop, rejection of missing required automation capability and clean explicit retry. Verify compatible fallback separately.
- [ ] 2.6 Amend Principle IV in `openspec/constitution.md` for production server playback. State the rationale, apply the appropriate semantic version bump, prepend a Sync Impact Report, preserve the original ratification date and synchronize affected configuration and guidance in the same change. Verify the standalone CSD path, host grants and portable boundary in the updated guidance.

## Delivery

- [ ] 3.1 Checks — Run focused host, compiler and desktop cases, `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Verify the locked standalone build and separately run actual engine acceptance. Verify native CTest and live client wire compatibility for meter and terminal support. Run `pnpm test` and `pnpm lint` for shared changes. Review exact CSD and native/Node/Chromium parity where generation changed.
- [ ] 3.2 Licensing — Verify the proof's reviewed transport terms and the actual bundle notices. Run `pnpm rust:licenses` for changed graphs and check the assembled bundle against `apps/blue-gpui/notices.sh`.
- [ ] 3.3 Review — Independently review takeover, teardown, authorization, reentrancy, transport clock, old meter evidence and fallback. Resolve findings and rerun affected checks.
- [ ] 3.4 Evidence — Record engine, host, parity and platform results in `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/host-execution/evidence.md`.
- [ ] 3.5 Visual — Compare matched Electron and GPUI screenshots of idle, playing, stopped, detached and diagnostic states at the same theme, scale, width and zoom. Record differences separately from audio and measured-meter evidence.
