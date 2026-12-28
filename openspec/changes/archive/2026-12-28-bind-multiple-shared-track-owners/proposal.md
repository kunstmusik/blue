## Why

A single generated voice cannot establish that the Mixer can distinguish several embedded Track instruments. Misidentifying one Track can apply gates, Sends and faders to the wrong voice.

## What Changes

Carry each eligible Track through startup and updates by its layer, group, strip, linked identity and generated instrument. Check ownership across reload, history, replacement and live playback.

## Capabilities

### Modified Capabilities

- `csd-generation` — Resolve multiple Track owners in a shared Mixer.

## Impact

Portable routing model and controlled host playback verification. No new runtime, system services or permissions.
