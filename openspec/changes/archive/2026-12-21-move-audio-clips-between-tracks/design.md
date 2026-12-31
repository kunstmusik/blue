## Context

Moving a recording to a different Track should preserve its identity and route it through the destination.

## Goals / Non-Goals

Support one undoable cross-Track AudioClip placement and preserve the authored excerpt and fades. Exercise mixed object order, invalid destinations, cancellation, save and reopen, and timing and audio comparisons.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx and AudioClipWaveformEditor.tsx, plus the Score Track canvas at 2986ed5aa. Compare the same selected Track and recording in dark macOS screenshots at 1200×768 and 100% zoom and 900×650 at 120% zoom on a 2× display. Check timing fields, waveform limits, gestures, competing drafts and session ownership.

## Decisions

Use the document-owned identity index and reversible placement. Keep mixed clip slots ordered, preserve other objects and reject invalid transfers before publication.

## Risks / Trade-offs

Move — When a clip moves between eligible Score Tracks, the existing clip identity follows the new placement.

Undo — When the placement is undone, the original interleaving, routing and timing are restored.

Cancellation — When an invalid or stale gesture finishes, neither Track receives a partial edit.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
