## Context

An author needs to see and change which part of a recording plays.

## Goals / Non-Goals

Expose reversible source-range changes for Score Track clips and local waveform magnification. Test forward, reverse and legacy sources, rejected bounds, local navigation and selection changes.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx and AudioClipWaveformEditor.tsx, plus the Score Track canvas at 2986ed5aa. Compare the same selected Track and recording in dark macOS screenshots at 1200×768 and 100% zoom and 900×650 at 120% zoom on a 2× display. Check timing fields, waveform limits, gestures, competing drafts and session ownership.

## Decisions

Keep viewing state per editor. Validate persisted metadata, bounds and fades before swapping a clip. Use the existing preview path and document waveform resolution limits.

## Risks / Trade-offs

Bounded recording — When an author selects a valid interval, the source bounds and displayed timing match the selected excerpt after reload.

Local zoom — When a user changes waveform magnification, other timelines and project history are unaffected.

Rejected input — When a new bound is invalid, the existing excerpt survives unchanged.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
