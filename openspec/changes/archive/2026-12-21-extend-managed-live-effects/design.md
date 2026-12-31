## Context

Electron can publish Mixer effect changes during playback. The managed chain currently recognizes only direct lane assignments.

## Goals / Non-Goals

Extend eligible live stereo effect processing while preserving dependency checks and atomic publication. Exercise the additional effect with real PCM, refusal, corrected retry and history.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Changed effect — When a supported effect revision is accepted, the intended stereo output is heard in the same run.

Rejected effect — When an unsupported processor is proposed, the installed chain stays authoritative and a later valid revision can succeed.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
