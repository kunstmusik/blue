## Context

A composer who saved a working route should be able to reopen it and keep editing during the next shared performance. Electron follows the live binding and its control owner in `packages/blue-app/src/main/live-routing-reconciliation.ts` and `engine-bridge.ts`. Compare `score-automation-runtime-sync.ts` and the shared session in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Rust uses the existing route receipt and Score clock. Keep the Mixer after all audio producers.

## Goals / Non-Goals

Use the saved compiled layout as the reference for a delayed start and subsequent live Mixer gestures. Test the sound from the restored controls and an independent path with Clips and Score. Leave automated startup, simultaneous curve and topology replacement, reassigning an active Send and new panner coordinates for independent qualification.

## Decisions

Use the admitted layout for startup comparison. Neither a stale start nor a later fader may silently install a rejected structural edit. Preserve the current Score-first meter, clock, duration and gate checks. Compare `packages/blue-app/src/main/live-routing-workflow.integration.test.ts` and verify the actual stored signal before editing. Keep compiled control delivery separate from dynamic ownership. Qualify the explicitly exercised variations only.

## Risks / Trade-offs

A hard-coded source and Master layout could either abandon a valid loaded control or make a handoff apply a deferred path. Preserve the prior sound on refusal. Revert this opt-in path independently if a held source cannot be preserved.

## UI scope

No visible change. Keep the existing gesture, typography, history and keyboard paths. Test the runtime effects of this change separately from pointer and physical audio checks.

## Constitution and license review

Original Rust implementation and fixtures in the existing GPL-3.0-or-later scope. Electron is a behavioral reference. No new runtime, build or packaging dependencies, Node integration, platform services, assets, third-party code or notices.
