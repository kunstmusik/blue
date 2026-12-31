## Context

A legacy clip cannot be calibrated by the existing bounded-only speed command.

## Goals / Non-Goals

Allow direct BPM, beats and Original seconds entry on eligible Score Track recordings through typed document operations. Verify cancellation, stale drafts, calibration on legacy projects, timing, undo, XML and generation.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx and AudioClipWaveformEditor.tsx, plus the Score Track canvas at 2986ed5aa. Compare the same selected Track and recording in dark macOS screenshots at 1200×768 and 100% zoom and 900×650 at 120% zoom on a 2× display. Check timing fields, waveform limits, gestures, competing drafts and session ownership.

## Decisions

Use authored timing as the source of truth. Respect mode semantics, reverse playback and fades. Keep scheduling and tempo ramps separate.

## Risks / Trade-offs

Calibration — When a user supplies a positive source tempo, the current excerpt supplies the duration for beat calibration.

Reverse duration — When a reverse Original excerpt receives a shorter duration, the audible starting edge stays anchored.

Unavailable source — When a requested conversion needs missing recording metadata, the editor reports a failure without changing the clip.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
