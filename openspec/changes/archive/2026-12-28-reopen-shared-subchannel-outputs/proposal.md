## Why

The shared Mixer still limits reopened projects to two addressed Subchannels and direct main outputs to Master. Empty Subchannels and nested main outputs are useful to composers building a mix.

## What Changes

Resolve saved main outputs in render order, preserve empty strips and reject invalid destinations or cycles. Keep nested Subchannel Sends distinct from main outputs.

## Capabilities

### Modified Capabilities

- `csd-generation` — Reopen eligible main-output paths through multiple Subchannels.

## Impact

Portable routing model and controlled host playback verification. No new runtime, system services or permissions.
