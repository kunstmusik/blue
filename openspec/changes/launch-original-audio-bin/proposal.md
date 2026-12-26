## Why

Audio bins round-trip, but launcher.rs refuses their events and shared/wire.rs emits zero prepared readers for Clips. Score media evidence does not establish launcher support.

## What Changes

Qualify one one-shot Original-speed WAV bin in a fixed-tempo project with no concurrent Score material. Use a granted immutable source and one existing managed launcher. Keep live replacement out of this first playback proof.

## Capabilities

### Modified Capabilities

- `csd-generation` — Original audio bin preparation.
- `host-execution` — Reader ownership for a launched audio bin.
- `desktop-workbench` — Audio bin launch from Clips.

## Impact

Phase 208b affects one Original audio bin. Keep existing project formats, permissions and dependencies. Loop refresh, mixed synth and media graphs, shared Score handoff with audio and stretched bins need separate reader lifetime proofs.
