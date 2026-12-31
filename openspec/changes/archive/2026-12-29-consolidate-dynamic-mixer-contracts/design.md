# Design

## Context

Phase 365 retains the current dynamic Mixer contract. A route candidate resolves once. The desktop predicts switch, gain, parallel routing, Send amount and publication decisions before the host can know the outcome of earlier work.

## Goals / Non-Goals

Share the prediction and exact manual control comparison. Preserve authored ordering, Master last, Subchannel and Send identity, Undo/Redo, linked edits, stale reply rejection and recovery. Leave engine admission, processor counts, queue ordering and native audio code intact.

## Decisions

- Give the portable candidate named address ceilings derived from the existing two sites per strip and Send token range. Check the host wire constants against them at compile time. Validate returned capacities before trusting any slots. The worker continues to pass negotiated limits and actual owners for delivery.
- Resolve a detached candidate once per prediction and keep its proposed owners alongside it in a private desktop type. The seven checks in mixer.rs clone their input. The eighth in dependency.rs already owns a disposable candidate. Its control check excludes automation while allowing cold control changes. Bootstrap retains its exact startup graph lengths. Reuse the equality check for manual controls and switches at parallel admission and delivery, retaining both graph checks and distinct revision guards. A gate witness alone requires a narrower comparison.
- Keep platform services and lifetimes intact. A preview has no authority to commit. It expires at its caller and never replaces the host receipt. Refused or stale replies cannot transfer ownership.

## Risks / Trade-offs

Test that the original remains deliverable after a prediction and can still fail at lower session limits. Check oversized wire reports independently and exercise a paced stereo Subchannel edit with history. No new playback permissions or physical audio claims.

## UI scope

No visible change. Desktop work is limited to internal reconciliation before engine delivery.

## Constitution and license review

Rechecked model, host and desktop ownership against the constitution. Original Rust changes stay within the existing GPL-3.0-or-later scope. No third-party code, assets or new runtime, build or packaging dependencies. Existing MIT protocol references and notices remain intact.
