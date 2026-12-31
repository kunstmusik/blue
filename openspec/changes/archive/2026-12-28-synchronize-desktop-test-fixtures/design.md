## Context

Two media-import tests wait a fixed interval, and direct Code Repository dialog tests instantiate a full project.

## Goals / Non-Goals

Measure time and behavior separately. Keep runtime behavior, features and release policy intact.

## Decisions

Coordinate the two lock tests at actual contention. Use a smaller window fixture for direct dialog tests, retaining the Workbench for real project, dispatch and insertion scenarios.

## Risks / Trade-offs

Exercise lock contention and failure, draft focus and cancellation. Compare repeated focused cases and keep the 100-cycle zoom, termination and audio coverage. Revert the trial if it weakens coverage or does not justify its cost.

## UI scope

No visible change. This measures development tooling on existing application behavior.

## Constitution and license review

Reviewed the independent workspaces and measurement policy before and after design. Original work within the existing license scope. No new runtime, build or packaging dependencies, services, Node helpers, assets or notices.
