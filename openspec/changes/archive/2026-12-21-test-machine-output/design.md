## Context

Machine Test currently covers local score generation with incomplete support for scripted content.

## Goals / Non-Goals

Generate Machine Test output with the same supported runtime gates as the selected project and an isolated instrument scope. Compare controlled score, audio and combined examples and verify stale result rejection. Keep external commands unavailable.

## UI scope

No visible change. Use the existing Test action and Generated Score dialog unchanged.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Denied runtime — When a script would need an unavailable host, no script starts and a diagnostic is returned.

Private output — When a supported Machine is tested, preview notes use the detached placement and preserve the project and playback state.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
