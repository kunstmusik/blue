## Context

The settled shared delay capture waits much longer than the retirement fade. Pending queue tests do not show what the native processor produces during that interval.

## Goals / Non-Goals

Preserve project files, public APIs, behavior, platform support and the independent Rust workspaces.

## Decisions

Use a real, silent Csound performance driven in 64-frame blocks at 48 kHz. Remove a saved stereo delay and restore a fresh instance 64 to 448 frames later. Repeat from a restored instance. Compare independent PCM predictions for both lanes, including the first echoes at 624 and 912 frames.

## Risks / Trade-offs

Cover a cancelled removal and a restoration after expiry. Verify distinct processor ownership, applied revision and actual frame at every transition, including held source continuity and no duplicate processing. Keep block-controlled audio and desktop interaction evidence separate.

## UI scope

No visible change. No user interface comparison is required.

## References

Use `packages/blue-app/src/main/live-mixer-reconciliation.ts`, the live routing workflow and `native/blue-engine/tests/cpp/test_live_mixer_revision.cpp`. Check the Phase 294f shared owner and receipt limits separately. Preserve the same source and Master-last scheduling.

## Constitution and license review

Add original tests in the existing MIT native engine scope. Do not copy the Rust or Electron implementation into the engine. Keep Csound dynamically loaded and use the existing public SDK and notices. No new dependencies, generated assets, packaged contents, permissions, hardware output or production Node usage.
