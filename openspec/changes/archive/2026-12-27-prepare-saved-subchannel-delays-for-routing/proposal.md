## Why

A composer reopening a Send into a Subchannel with a fixed stereo delay can adjust its level, but a live destination change needs a plan that retains the original delay owner.

## What Changes

- Qualify a single enabled, unbound stereo delay at Subchannel Pre in a manual startup Mixer.
- Prepare a dedicated shared routing plan with one initialized processor, its original identity, and verified source, Send and strip ownership.
- Preserve compiled fallback and reject conflicting definitions, unknown taps and stale source layouts.

## Capabilities

### Modified Capabilities

- `csd-generation` — Prepare a retained delay on a saved Subchannel

## Impact

Portable model and CSD construction for an explicitly selected shared profile. Leave the existing manual and ordinary playback paths unchanged. Keep arbitrary effect code, automated racks and new resource access outside this change.
