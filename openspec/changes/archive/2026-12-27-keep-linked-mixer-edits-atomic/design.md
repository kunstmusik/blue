## Context

An invalid later step of an internal channel plan could leave an earlier change visible after rejection. No ordinary project gesture is known to create the invalid plan today. Follow the Phase 217 audit and the current Rust ownership requirements.

## Goals / Non-Goals

Portable changes to Arrangement and Score ownership, Mixer channel operations and history. No new edit type or serialization change.

## Decisions

Use existing staging for fallible structural changes or complete preflight before publication. Keep compact inverses, identity ordering and allocation rules. Apply each plan once to the relevant owner state and avoid staging unrelated edits.

## Risks / Trade-offs

Later checks can fail after removing Score cells or changing instrument order. Verify live keys, automation references, clip ownership, revisions, history and selection on failure. Never rewind the identity allocator. Keep original removal and restoration order.

## UI scope

No visible change. The work strengthens an existing model invariant.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.
