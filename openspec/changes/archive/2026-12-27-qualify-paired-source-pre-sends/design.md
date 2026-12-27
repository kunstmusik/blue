## Context

At e93c00773 the Phase 207a startup filter and fixed graph validator each accept only one source Pre Send. Electron's packages/blue-data/src/mixer/live-mixer-plan.ts associates sends with ordered sites. The native MixerRoutingPlan validates each token, owner and destination independently. The existing Rust companion already emits each compiled token before or after the stock fader.

## Goals / Non-Goals

Support two existing unautomated Pre Sends per eligible source in stereo Score playback. Do not admit a third, return Pre Sends, live pan routing, automation or new runtime topology. Preserve the current Master profile and ordinary generation.

## Decisions

- Use one limit for authored qualification and graph validation. Do not loosen the shared guard for submixes. Keep additive operations in startup order and associate changed values and destinations with stable keys even if the author reorders siblings.
- Keep native authority in the current run and confirmed graph. A moved Send waits for replay and loses transient authority. Cancel or restore only the owning preview. Invalid or stale publications leave the prior route available for correction. Keep all edits and undo in existing typed project operations.
- Reuse fixed token arrays and ordinary route controls. A general unbounded extension would require additional capacity and timing work. A new opcode would duplicate the existing routing contract.

## Risks / Trade-offs

Misordered owners or static writes left in place could double a contribution. Exercise two different paths, then converge them on one return. Check stereo ratios, a continuous held tone, rejected updates, bypass and undo under paced null capture. Verify live TypeScript stock generation separately. A null capture supplies no physical device evidence.

## Migration Plan

No migration. Restoring the prior limit reverts these projects to ordinary playback. macOS and Linux retain managed transport. No Windows transport change.

## UI scope

No visible change. Existing Send gestures and cancellation use the same desktop queue. Verify the second token through the desktop delivery path.

## Constitution and license review

Original work and the existing Blue live-two-tap fixture in GPL-3.0-or-later scopes. Use the existing MIT TypeScript behavior reference and notices. No new dependency, Node requirement, native service, permission, copied source, asset or distribution change. Recheck after integration.

## Delivery after a rejected projection

The comparison projection can advance before the engine acknowledges it. A later sibling edit must not carry that projected value on a missing or moved Send. Mark absent compiled owners in token order and retain a projected Mixer only in that case. Resolve the missing destination, amount and enabled state against the last receipt at delivery, recomputing solo and mute gates before the desktop opening check. The managed worker repeats that resolution against its own graph, independently of the desktop. Reject a different resolved graph after a status refresh. Preserve rack retention, receipt fences and existing transient cancellation. Queue coalescing never counts as a receipt. No new native messages.

## Confirmed routing

The native graph carries effective gates. It cannot distinguish a mute from exclusion by an unrelated Solo. Keep the mute inputs with each accepted revision on both sides of the in-process queue, including a confirmed no-op under Solo. Absent strips drop Solo and retain their confirmed output and mute. Uncompiled destinations keep the last confirmed path. A mismatched resolution before native delivery refuses the new graph. The wire format stays unchanged.
