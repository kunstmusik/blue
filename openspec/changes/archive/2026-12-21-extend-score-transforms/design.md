## Context

A selection of unlike SoundObjects must support the same position edits as a selection of score text.

## Goals / Non-Goals

Support shift, reverse, alignment, Follow the Leader and grouping on compatible SoundObject selections, and set subjective duration from validated objective measurements. Exercise mixed authored units, nested objects, host-free measurements, stale revisions and atomic history.

## Electron UI reference

At f22daf764 use packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx and ScoreTimeCanvas.tsx for command placement and eligibility. The Phase 121 dark Score menu screenshot baseline at 1200×768 (100% zoom) and 900×650 (120%) on a 2× display shows conversion before alignment and time commands. Capture the updated GPUI menu at both sizes. Preserve disabled states where possible, document host-dependent commands and differences for unsupported Track destinations.

## Decisions

Use the keyed Score walk and validate all coordinates before changing the first placement. Compare packages/blue-app/src/shared/project-editor/patch-score.ts. Preserve the original coordinate payload in each inverse. Do not launch a script for a duration command.

## Risks / Trade-offs

Mixed selection — When several compatible placements move together, their content and stable keys survive the move and its inverse.

Measurement failure — When any selected object cannot yield a finite positive duration without a missing dependency, the whole measurement fails without publishing an edit.

Unchanged measurement — When all durations already match, history and redo remain intact.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
