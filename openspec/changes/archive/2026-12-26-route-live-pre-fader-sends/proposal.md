## Why

The routing publisher indexes post_sends and post_send_keys only. Existing gate support for both taps cannot publish a changed Pre destination.

## What Changes

Qualify an existing fixed Pre Send on an eligible stereo source. Support amount preview, cancellation, committed level, bypass and retargeting among compiled buses while preserving Post behavior.

## Capabilities

### Modified Capabilities

- `csd-generation` — Tap identity for a routed Pre Send.
- `host-execution` — Confirmed pre-fader Send edits.

## Impact

Phase 207a affects live pre-fader Sends. Keep existing project formats, permissions and dependencies. Keep parameterized inserts, Pre effects, other pan modes, shared playback and additional Orchestra types as separate measured follow-ups.
