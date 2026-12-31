## Context

Existing output switches do not cover retargeting a send to another return.

## Goals / Non-Goals

Retarget an eligible send between installed return destinations with graph validation. Check feedback refusal, recovery, history and native output against known channel signals.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Reroute — When an installed send targets another compatible return, its contribution reaches the selected destination.

Feedback — When a candidate would close a feedback loop, the running graph stays intact and a valid retry is possible.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
