# Tasks

## 1. Reproduce and bind

- [x] 1.1 In `rust/parity/audio.mjs` or an adjacent opt-in audio case, show how the Phase 66 automated gain differs between today's one-shot realtime playback and disk. Record a non-silent fixed control, onset windows and a failing frozen-curve assertion with stated tolerances.
- [x] 1.2 In `rust/crates/blue-data/src/project/csd/playback.rs` expose a detached native plan from one compile, with exact resolution and unambiguous owner-to-channel mapping. Compare against live TypeScript and the maintained numeric JS shape. Test signed and fractional resolutions, collisions and invalid inputs.
- [x] 1.3 Compare render-start projection and timing in `project/transport.rs`, `csd.rs` and `rust/parity/playback4.mjs` for native and both WASM targets. Include equal times, nonzero start, cut within a segment, ramps and step tempo, standalone authored tempo, missing clock, authored tempo plus an active map, seeded or ended lines and a fresh pass. Check midpoint values and reject unqualified cases.

## 2. Host-owned server

- [x] 2.1 In `rust/crates/blue-host` choose a compatible ZeroMQ transport after checking platform support, licenses, build inputs and package distribution. Prove the native-only choice leaves WASM and standalone builds independent of Electron and document its prerequisites.
- [x] 2.2 Match `packages/blue-engine-client/src` and the native automation protocol tests with byte fixtures for headers, channels, decimal text, curves, replies and events. Reject malformed lengths, unknown versions, missing capabilities, invalid counts and out-of-budget responses before publication.
- [x] 2.3 Implement a worker with private endpoints, owner and launch verification, deadlines, bounded pending requests, event handling and child cleanup. Test wrong peer, missing executable or SDK, stale pass, cancel during startup, blocked output, failed compile, lost response, exit and replay with a scripted peer.
- [x] 2.4 Trace the real child through options, compile, fixed values and automation installation, score, start, state, stop, destroy and reap. Verify an injected admission failure prevents start. Separately test a submitted score with a performance error and confirm a fresh launch cannot accept an old reply.
- [x] 2.5 Preflight real exports before seeding fixed values. Test a missing export and 256 versus 257 active definitions across batches. Verify complete adoption at supported capacity, rejection beyond it and no write or cleanup to an endpoint rebound to a different process.

## 3. Measured output

- [x] 3.1 With the existing null capture hook, compare automated steady and transition windows to expected gain and disk. Fail on silence, swapped channels, missing output or fixed gain. Verify a new start partway through the ramp and a second isolated play. Record sample rate, block size, engine build and observed deltas.
- [x] 3.2 Test a manual write to the installed curve while running under controlled pacing. Check the engine rejection and unchanged sound. Keep this distinct from accelerated startup capture. Document how to repeat both cases with a supplied engine and no hardware output.

## Delivery

- [x] 4.1 Checks — Run the focused host and native protocol cases, opt-in audio comparison, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Repeat the isolated source export and cross-package tests if shared dependencies change.
- [x] 4.2 Licensing — Run `pnpm rust:licenses`, check pinned sources, transitive notices and bundle staging for affected features. Verify separate engine and Csound distribution boundaries.
- [x] 4.3 Review — Independently review clock and control agreement, ambiguous requests, bounded work, ownership, teardown and the negative audio control. Resolve findings and repeat affected checks.
- [x] 4.4 Evidence — Record reproducible audio, parity, failure and cleanup results in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/host-execution/evidence.md`. State what remains unverified on hardware.
