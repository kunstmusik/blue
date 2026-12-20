# Phase 66.5 — Prove realtime automation on Blue Engine

## Why

An assigned curve can round-trip and sound correct in a disk render while project playback holds its starting value. Before building more editors, prove one real automated mix through the engine and measure its audio.

## What Changes

- Take a validated Phase 66 owner and compile the exact channel, decimal resolution and pass-relative automation data.
- Exercise a native Rust client against a privately launched ordinary Blue Engine server in an opt-in, device-free integration test. Require audio measurements, fixed controls and a negative case that exposes a frozen curve.
- Keep the adapter reusable by Phase 71 and leave current GPUI playback, disk export and raw CSD launch in place.

## Capabilities

### Modified Capabilities

- `csd-generation` adds a validated playback binding and time projection without changing existing numeric fields.
- `host-execution` adds an isolated server proof with bounded requests, ownership checks and complete teardown.

## Impact

The compiler stays portable. Native process and transport support belongs in the host. Review ZeroMQ client dependencies, licenses and standalone build impact before selecting a transport. Preserve existing C++ protocol, TypeScript reference, engine packaging and opt-in execution. This phase establishes audible behavior for one host-free case. It does not enable a different Play button path.
