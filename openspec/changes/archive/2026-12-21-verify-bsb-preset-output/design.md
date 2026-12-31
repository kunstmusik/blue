## Context

Selection feedback alone cannot prove that a recalled control is used by the next compile.

## Goals / Non-Goals

Verify recall through the editor and check the generated parameter value in the next render. Exercise undo, redo and reopening the saved project without losing the selected preset or its bound value.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use a controlled instrument and committed state. Keep generation evidence separate from hardware and live replacement.

## Risks / Trade-offs

Recall — When a performer selects a preset with a different bound value, the generated instrument uses the recalled value.

Persistence — When a recall is undone, redone and saved, the reopened project retains the resulting preset and control state.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
