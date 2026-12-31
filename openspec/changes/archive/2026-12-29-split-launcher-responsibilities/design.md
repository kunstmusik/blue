# Design

## Context

One Player run owns the launcher handle, shared observation, cancellation and worker. The handle retains its initial revision for metering and independently advances UI input state. The worker owns engine I/O. Clip refresh already has a separate latest-snapshot worker and publication barriers.

## Goals / Non-Goals

Separate responsibility boundaries while retaining the actual startup sequence, retry eligibility and command loop. Avoid redesigning command enums, callbacks, meter lifetime or transport negotiation.

## Decisions

- Keep shared contracts, status projection, activation identity, meter pass and control handoff in the launcher parent. Extract Handle admission and channel construction, Player integration, Startup preparation and worker performance. Keep dispatch and its reports together with the loop that consumes them.
- Admission records targets before enqueue. Dispatch rechecks them after refresh, observes retirement and preserves cancellation ordering. Retain startup fallback only for definitive refusal. An ambiguous submission cannot start another performer.
- Use the existing refresh module for the pending-crossing predicate. Only the serving thread publishes. Cancellation and Drop still wake and retire the preparation worker, discard late results and invalidate the meter pass.
- Keep existing test modules and names. Limit newly shared helpers to the launcher subtree. Explicitly retain server scope for Handle methods currently used by the server.

## Risks / Trade-offs

A moved method can accidentally change visibility or resolve a different parent. Compare moved bodies, test discovery and ignored IDs, then exercise cancellation, stale target rejection, permission loss, handoff, fallback, shutdown and paced silent playback. Keep physical device claims separate.

## UI scope

No visible change. The existing Player API, controls, messages and render paths remain intact.

## Constitution and license review

Checked ownership, engine isolation and lifecycle requirements before and after design. Existing GPL-3.0-or-later Rust code moves within the desktop package. No third-party additions or new runtime, build or packaging dependencies. No notice, permission, service or distribution changes.
