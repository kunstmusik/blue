## Context

Some desktop calculations have no UI dependencies, yet a focused test still builds and links the whole desktop binary.

## Goals / Non-Goals

Measure time and behavior separately. Keep runtime behavior, features and release policy intact.

## Decisions

Trial an internal render command planner library in a disposable export. Compare its resolved dependencies, focused tests and downstream test and binary rebuilds with the existing application. Repeat the baseline UI edit.

## Risks / Trade-offs

Preserve test counts and the separate portable workspace. Reject an extraction if its integration or maintenance cost outweighs the benefit for normal edits. Revert the trial if it weakens coverage or does not justify its cost.

## UI scope

No visible change. This measures development tooling on existing application behavior.

## Constitution and license review

Reviewed the independent workspaces and measurement policy before and after design. Original work within the existing license scope. No new runtime, build or packaging dependencies, services, Node helpers, assets or notices.
