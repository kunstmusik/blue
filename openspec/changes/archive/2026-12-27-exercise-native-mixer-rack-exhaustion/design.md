## Context

A logical token refusal does not test the native processor pool. A draining processor can leave no rack available before an expiry block finishes.

## Goals / Non-Goals

Preserve project files, public APIs, behavior, platform support and the independent Rust workspaces.

## Decisions

Use the real cold compiler and a silent 16-rack fixture. Measure refusal with one draining rack, inside the expiry block, and successful explicit recovery with a fresh token after that block completes.

## Risks / Trade-offs

Check that the confirmed mix, active owners and audio samples survive refusal. Cover a bypassed reservation and cancelled preparation. Keep the production Rust insert limits and distinguish processor capacity from compilation or token limits.

## UI scope

No visible change. No user interface comparison is required.

## References

Use `packages/blue-app/src/main/live-mixer-reconciliation.ts`, the live routing workflow and `native/blue-engine/tests/cpp/test_live_mixer_revision.cpp`. Check the Phase 294f shared owner and receipt limits separately. Preserve the same source and Master-last scheduling.

## Constitution and license review

Add original tests in the existing MIT native engine scope. Do not copy the Rust or Electron implementation into the engine. Keep Csound dynamically loaded and use the existing public SDK and notices. No new dependencies, generated assets, packaged contents, permissions, hardware output or production Node usage.
