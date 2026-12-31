## Context

A single raw reader cannot describe overlapping or calibrated recordings.

## Goals / Non-Goals

Prepare bounded, independently keyed Score Track events and reuse qualified constant-tempo stretch recipes through the existing portable model. Compare Sync and Re-Pitch and document Electron's variable tempo limits, ordinary playback fallback and mid-excerpt constraints.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Match packages/blue-data/src/score/runtime-score.ts, track-audio-playback.ts and the Electron shared playback preparer. Reuse existing source authorization. A portable recipe is data, never executable authority. Use named WASM responses bound to document, revision and authored paths.

## Risks / Trade-offs

Concurrent sources — When eligible excerpts overlap, each reader has independent timing and a stable media assignment.

Timing limits — When stretching would cross an unsupported change of tempo, preparation declines without approximating the tempo.

Original timing — When a variable clock can render through ordinary CSD, the scheduled limitation cannot disable supported ordinary playback.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
