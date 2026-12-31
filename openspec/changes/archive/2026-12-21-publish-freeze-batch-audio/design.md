## Context

A late failure or cancellation must leave the project and existing media intact.

## Goals / Non-Goals

Toggle eligible ScoreObjects together through the Score menu, staging all required new media before committing the project change. Test partial render failure, conflicts, cancellation, stale completion, cleanup and retention of accepted recordings.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx and packages/blue-app/src/main/freeze-score-objects.ts at 1e5fced62. Compare Score context menu screenshots with a selection at 1200×768 and 100% zoom and 900×650 at 120% zoom on macOS. Preserve the native menu presentation. Document eligibility and progress differences.

## Decisions

The project owns one offline job and revision fence. Preserve the existing audio grant and no-overwrite policy. Sequential preparation bounds renderer resources. On publication failure remove only artifacts still owned by this job.

## Risks / Trade-offs

Mixed selection — When a selection contains sources and frozen objects, only the sources require new recordings.

Partial output — When one item completes before another fails, the batch releases its temporary recordings without publishing changes.

Retained audio — When a user undoes a completed operation, published recordings remain available for redo or a saved version.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
