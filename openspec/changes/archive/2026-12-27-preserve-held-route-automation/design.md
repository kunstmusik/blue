## Context

The engine applies pending route writes at the start of a block. Automation can evaluate after the current drain and before the next one. Completed automation can skip unchanged values. Waiting in a client would depend on predicting the performer's progress.

## Decisions

Invalidate cached automation bindings once when accepted route writes displace held values. The performer can reassert still-owned definitions in the same block. A deleted definition cannot return. Keep release, gates and stale or empty controls isolated. Use a separate advertised capability for clients that require this behavior. Preserve current protocol messages, real-time ownership, no blocking, no new allocation in the drain and no retry of uncertain commands.

## UI scope

No visible change. Existing controls, actions, sizing and typography remain intact. Compare behavior with Electron at 395f08b77 using a deterministic interleaving in the shared engine.

## Constitution and license review

Original implementation and tests in the existing MIT native engine. No external code, dependencies, assets, notices, new native platform services, additional Node requirements or helper changes. Use silent playback only. No new authority for scripts or external commands.
