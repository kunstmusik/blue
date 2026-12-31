## Context

An eligible shared stereo session can create a Subchannel and a Send live. Once saved, the same manual path can prevent dynamic routing on the next launch. Electron follows the live binding and its control owner in `packages/blue-app/src/main/live-routing-reconciliation.ts` and `engine-bridge.ts`. Compare `score-automation-runtime-sync.ts` and the shared session in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Rust uses the existing route receipt and Score clock. Keep the Mixer after all audio producers.

## Goals / Non-Goals

Admit a saved manual source Send with one processor-free Subchannel to Master in a qualified shared session. Use the compiled channel and Send identities and keep newly created controls distinct. Leave automated startup, simultaneous curve and topology replacement, reassigning an active Send and new panner coordinates for independent qualification.

## Decisions

Compare the saved 0.375 Send in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Start with a direct numeric source, at most one source Pre or Post Send, one empty Subchannel, manual controls, no panning or authored effects, and all main outputs to Master. Check plan binding, gates, meter keys, compiled Send slots and exact restoration after a pending startup edit. Preserve the current dry startup. Check the same boundary before exposing an ordinary Score plan to a shared runtime. Broader graphs need separate evidence.

## Risks / Trade-offs

Compiled controls have their own writers. Reallocating them as new controls could change gain or misdirect a pending edit. Preserve the prior sound on refusal. Revert this opt-in path independently if a held source cannot be preserved.

## UI scope

No visible change. Keep the existing gesture, typography, history and keyboard paths. Test the runtime effects of this change separately from pointer and physical audio checks.

## Constitution and license review

Original Rust implementation and fixtures in the existing GPL-3.0-or-later scope. Electron is a behavioral reference. No new runtime, build or packaging dependencies, Node integration, platform services, assets, third-party code or notices.
