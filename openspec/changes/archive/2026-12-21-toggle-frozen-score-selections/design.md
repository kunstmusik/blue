## Context

Authors need one undo step when freezing several objects or restoring a mixture of sources and rendered objects.

## Goals / Non-Goals

Apply one reversible operation for a selection of distinct eligible placements using the same document, revision and history state. Verify rejection of invalid items, exact source restoration, order, undo, redo and persistence.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Keep the existing supported rendering contexts and private source storage. Check all targets before publishing changes and keep each placement identity.

## Risks / Trade-offs

Mixed actions — When the selection contains frozen and eligible unfrozen objects, each object toggles once and one undo restores the selection contents.

Invalid target — When any target is duplicated, stale or unsupported, the entire operation fails without a partial replacement.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
