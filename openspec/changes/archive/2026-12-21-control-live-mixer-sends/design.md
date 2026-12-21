## Context

A running route graph cannot yet update an existing post-fader send.

## Goals / Non-Goals

Allow a supported existing post-fader send to adopt level and enablement changes in one managed performance. Verify audible contribution and bypass, owner and revision checks, rejection and recovery.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Changed send — When a supported send amount or enablement changes, the correct destination receives the revised contribution.

Unknown owner — When a send no longer has the expected identity, the engine cannot adopt a revision for a different entry.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
