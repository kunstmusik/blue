## Context

A composer needs to inspect and preview an authored Track clip without hearing unrelated material, and use prepared media for more than a full-file event.

## Goals / Non-Goals

Show the selected Track clip in the lower editor with a source waveform, authored timing and an explicit Preview action. Use the selected-only audition path for the authored excerpt, respecting source grants, timing, fades, cancellation and stale identities. Extend the prepared Track profile to bounded original-speed source excerpts with verified source and reader identity. Keep unsupported cases on the ordinary engine path. Verify preview isolation, source offsets, real audio output and safe fallback. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx`, `AudioClipWaveformEditor.tsx` and `packages/blue-app/src/main/shared-project-playback.ts`. Selecting Source opens the lower Score Object Editor. A file and Preview row sits above left timing controls and the waveform with source boundaries. Compared captures of the dark macOS renderer at 2× using excerpt.blue with a stereo linked Track source at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 05627ee3a.

## Decisions

Use the existing selection, native media observation and Player lifetime. Keep preview detached from committed history. Like Electron, retain project-wide Global Score, orchestra and runtime setup. Only other Score placements and launcher content are removed. The toolbar owns Stop. Bound this scheduled increment to the existing one-Track one-reader contract and explicitly test nonzero offsets. Defer multi-reader sessions, scheduled stretch and live source replacement pending separate engine verification.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Original code in existing license scopes. No new runtime, build or packaging dependencies, Node launches, helper services or assets. Existing notices apply.
