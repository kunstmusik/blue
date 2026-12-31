## Context

During a sustained Clip, adding an independent path should preserve the earlier automated sound even if the Score joins. Electron follows the live binding and its control owner in `packages/blue-app/src/main/live-routing-reconciliation.ts` and `engine-bridge.ts`. Compare `score-automation-runtime-sync.ts` and the shared session in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Rust uses the existing route receipt and Score clock. Keep the Mixer after all audio producers.

## Goals / Non-Goals

Keep a held Clip active across safe parallel changes. Defer incompatible routing and preserve manual handback, mute and Undo. Leave automated startup, simultaneous curve and topology replacement, reassigning an active Send and new panner coordinates for independent qualification.

## Decisions

Use a queue snapshot of the current run, active shared owners and last acknowledged points. Compare resolved targets with the proposed shared layout and recheck on delivery. A changed owner, pending point or stale manual edit cannot authorize a new route. Keep the launcher and Score in the same session.

## Risks / Trade-offs

A pending switch or delayed response could otherwise publish a deferred level or silence the prior path. Preserve the prior sound on refusal. Revert this opt-in path independently if a held source cannot be preserved.

## UI scope

No visible change. Keep the existing gesture, typography, history and keyboard paths. Test the runtime effects of this change separately from pointer and physical audio checks.

## Constitution and license review

Original Rust implementation and fixtures in the existing GPL-3.0-or-later scope. Electron is a behavioral reference. No new runtime, build or packaging dependencies, Node integration, platform services, assets, third-party code or notices.
