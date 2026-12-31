## Context

A running Clips launcher can own an automated Send or Subchannel. Its ordinary routing proposal cannot safely attest that a separate new path leaves those writers intact. Electron follows the live binding and its control owner in `packages/blue-app/src/main/live-routing-reconciliation.ts` and `engine-bridge.ts`. Compare `score-automation-runtime-sync.ts` and the shared session in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Rust uses the existing route receipt and Score clock. Keep the Mixer after all audio producers.

## Goals / Non-Goals

Validate a shared proposal against its own running plan, clock and dynamic binding. Preserve private control identity and the check for an unchanged attachment through a separate route edit. Leave automated startup, simultaneous curve and topology replacement, reassigning an active Send and new panner coordinates for independent qualification.

## Decisions

Provide a dedicated opt-in projection on the shared companion. Require the same plan and running binding. Reuse the existing checks for active ownership, exact site and previous engine receipts. Continue to reject an ordinary projection on the shared companion and vice versa. The caller must still verify installed points and locks before publication.

## Risks / Trade-offs

A reused slot, a different attachment or a second launcher must never acquire a retained curve. Preserve the prior sound on refusal. Revert this opt-in path independently if a held source cannot be preserved.

## UI scope

No visible change. Keep the existing gesture, typography, history and keyboard paths. Test the runtime effects of this change separately from pointer and physical audio checks.

## Constitution and license review

Original Rust implementation and fixtures in the existing GPL-3.0-or-later scope. Electron is a behavioral reference. No new runtime, build or packaging dependencies, Node integration, platform services, assets, third-party code or notices.
