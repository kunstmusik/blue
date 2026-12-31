## Why

On a panned stereo Score a composer can change a Subchannel that existed at compilation. A newly installed Subchannel also needs Balance without waiting for another Play.

## What Changes

- Apply Balance downstream of both Send taps and before the gate and meter on a new Subchannel.
- Authenticate the parameter separately from the fader, preserve cancellation and history, and keep unsupported modes explicit.

## Capabilities

### Modified Capabilities

- `csd-generation` — Apply the verified runtime Balance matrix and leave ordinary rendering unchanged.
- `host-execution` — Authorize fresh Balance through the heard owner.
- `desktop-workbench` — Preview and commit a new Balance gesture during playback.

## Impact

Portable dynamic routing projection, native worker control validation, desktop live queue and tests. No new protocol messages or UI controls.
