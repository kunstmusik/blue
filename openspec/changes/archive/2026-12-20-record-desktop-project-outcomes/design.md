## Context

Compiler results alone cannot verify playback or rendered audio.

## Goals / Non-Goals

Record compile, playback and offline audio evidence independently by exact original path and digest. Require evidence for each asserted outcome and keep unobserved stages unrun.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

No inherited playback — When two paths share bytes but only one has evidence, the other path has no inferred desktop outcome.

Missing evidence — When a verified result lacks an evidence reference, the import fails.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
