## Context

Timeline color literals can drift independently despite shared presentation roles.

## Goals / Non-Goals

Name fixed timeline colors by role without changing displayed values. Preserve authored colors, selection alpha and timing rows. Compare matched Score frames.

## UI scope

No visible change. Color constants replace identical values in the existing timeline. Verify matched frames at two zoom levels.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Same state — When the timeline displays the same project and zoom before and after the refactor, the fixed colors and authored colors render identically.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
