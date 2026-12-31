## Context

Electron at `602ff4650`, `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2472–2480 and 2710–2730, waits for an independent insertion after a blocked group. Rust uses a cross-strip relocation and a single effect paste as its corresponding gestures.

## Goals / Non-Goals

Prove one disjoint single paste I after the exact observed middle paste X, move C before X and group G before C. Limit this proof to structural evidence. Audibility, native refusal, changed pass, setup and receipts belong to the playback owner.

## Decisions

Capture the destination and bounds of the insertion before mutation. Verify adjacency and publication identity. Use the new runtime key in the published chain, including explicit append. Exclude both the mover origin and the blocked destination chains. Validate the group's keys against its original neighbors. Remove only those copied keys on a detached movement image of the new document. Restore C at its captured origin and strip X on a separate read-only view. Hold only the refreshed movement image while waiting. A subsequent correction or removal reuses that image.

Use observed X, C and G slots for I, corrected X if needed and the mover respectively. Leave the true resolution revision for the full document. The host must establish these slots are unspent before use and confirm I before release. No projection carries editing authority or advances authored revision.

## Risks / Trade-offs

Drop proof after any unexpected publication or failed projection. Check independently for unchanged control bindings and renderable routing before delivery. Earlier insertion orders and multiple independent gestures remain deferred. Without I the original projection schedule still applies.

## UI scope

No visible change. Only portable routing projections and model tests change here.

## Constitution and license review

Original GPL-3.0-or-later Rust work in the existing scope. Electron supplies behavioral evidence. No new runtime, build, packaging or Node dependencies, helper responsibilities, services, grants, assets or notices. XML and history retain their existing owners.
