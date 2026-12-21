## Context

Sending both coordinates from a keyboard command can write the interpolated value into an untouched automation lane.

## Goals / Non-Goals

Provide additive typed setX and setY operations with one value and a widget key, keeping setXy for paired pointer gestures. Preserve the other axis's fixed and automated state through validation, live target selection, undo, redo and canonical reload.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use the existing single-scalar binding path. Apply no parameter update to an untouched coordinate. Keep project history and existing serialized XY pairs compatible.

## Risks / Trade-offs

Automated peer — When a Y change arrives with X between two automation points, the X curve and saved widget remain unchanged.

Manual peer — When a change targets the opposite axis of a manual parameter with a divergent fixed value, the original parameter still has its authored value.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
