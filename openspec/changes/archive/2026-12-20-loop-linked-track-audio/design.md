## Context

Linked Track mute and solo controls could only be compared using expanded WAVs. The same authored short looping source should play across multiple file boundaries.

## Goals / Non-Goals

Support unprocessed full-file looping Track audio with mono or stereo sources, seeks and clipped render ranges. Leave fades, excerpts and stretched audio for dedicated work.

## UI scope

No visible change. Compiler and audio verification only. No view, command or layout changes. Use the Phase 72 linked gate baseline and packages/blue-data/src/score/track/track-audio-playback.ts at 3adb0aa19 as references.

## Decisions

Retain the existing explicit host grant and media resolution boundary. Preserve non-loop output. Keep the source file short, account for start and file offsets in performed seconds, limit reading to the authored interval and route through existing linked channels.

## Risks / Trade-offs

A seek past EOF must wrap. Mixed voices using the same file must not share incompatible state. Reject unsupported processing and inconsistent metadata. Compare actual samples separately from generated source.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.
