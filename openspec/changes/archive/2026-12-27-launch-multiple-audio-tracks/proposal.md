## Why

A composer with two dry stereo loops on different Tracks cannot launch their scene. The managed engine can schedule multiple finite readers on the same clock, but the current launcher admits a single recording.

## What Changes

Prepare eligible Original audio cells across multiple Tracks, publish them together and allow an independent Track Stop. Check all authored bounds before capturing media. Refuse the graph if any recording is inaccessible or any binding exceeds the negotiated capacity.

## Capabilities

### Modified Capabilities

- `csd-generation` — Audio scene preparation.
- `host-execution` — Atomic audio scene publication.
- `desktop-workbench` — Multiple audio Tracks in Clips.

## Impact

Phase 258b extends the existing managed Clips path. Preserve project XML, project history, permission scope, the one-shot and Loop wire format, and the separate synth launcher. Mixed instrument and audio scenes, edits to sounding recordings and Score handoff remain separate work.
