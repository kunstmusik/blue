## Context

Selecting children can alter the source span and make a scaled or repeated ancestor play the wrong events.

## Goals / Non-Goals

Preserve the authored timing of the selected placements when creating a disposable audition copy through transformed ancestors. Account for occurrence boundaries, classic overhangs, empty windows and the compiler work limit without evaluating excluded scripts.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Scaled children — When an unselected sibling defines a source span, the selected notes keep their original timing.

Repeated children — When a repeat clips or omits the last occurrence, the audition range and generated notes follow the same rule.

Excessive work — When the occurrence budget is exhausted, a diagnostic prevents partial audition.

## Constitution and license review

Implement the behavior of MIT-licensed packages/blue-data/src/score/audition-project.ts at 5a7d8dcd2 within GPL-3.0-or-later Rust. Keep rust/LICENSE-blue-data-MIT. No additional dependency, asset, packaging change or Node service.
