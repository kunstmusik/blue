## Why

Electron’s `live-routing-workflow.integration.test.ts` edits independently routed sources in Score, Clips and joined playback. The Rust shared companion assumes a single assignment and source even when the project has two ordinary stereo voices and explicit links.

## What Changes

- Allow two compatible direct stereo numeric Orchestra writers with one-to-one source ownership, even when the mixer strip order differs from the arrangement. Retain the one-source behavior. Keep Track-owned ingress and unproved writers separate.
- Preserve the compiled ordering and identities of all strips and each saved manual Send in the admitted layout. Keep current per-tap, Subchannel, panning, startup automation and insert restrictions.
- Measure each of two held voices through separate control and routing gestures, including cancellation and history. Check startup identity, delayed changes and incompatible input.

## Capabilities

### Modified Capabilities

- `csd-generation` — Preserve independent numeric Orchestra sources in the shared Mixer

## Impact

Matching by position can retarget gain, mute, a Send or a meter. Never infer authority from a display name for another explicitly associated channel. Preserve the original attachment on rejected startup changes. Preserve project XML, startup CSD, typed history and existing runtime grants.
