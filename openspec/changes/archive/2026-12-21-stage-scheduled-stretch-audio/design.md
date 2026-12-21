## Context

Scheduled stretching needs reproducible derived bytes without exposing the user's live recording to a long-running reader.

## Goals / Non-Goals

Prepare immutable source and derived recordings under a bounded grant, retaining only validated media and cleaning up failures. Check source replacement, duplicates, output format and frame counts, cancellation, time and resource budgets.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use the existing native engine executable. Reuse the file grant and per-operation cancellation. Preserve host-free generation, no packaged script service or external network.

## Risks / Trade-offs

Derive — When a qualified clip requires a constant speed change, only the stock recipe consumes a verified private source.

Cancellation — When the caller cancels preparation, the child and temporary resources retire without publishing an event.

Replacement — When source bytes change before launch, the host refuses the stale plan.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
