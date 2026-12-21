## Context

Control changes must remain bound to the installed parameter after playback starts.

## Goals / Non-Goals

Verify a supported parameterized playback path across a change, refusal and recovery without mutating authored automation. Compare managed PCM with the intended parameter values and check stale session behavior.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Valid change — When the installed owner receives a supported control value, the signal reflects that value.

Invalid update — When a write no longer matches the parameter or run, it cannot alter another owner and valid playback can continue.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
