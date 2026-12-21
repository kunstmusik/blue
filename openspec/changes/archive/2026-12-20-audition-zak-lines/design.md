## Context

Audition must use the same Zak control channel behavior as ordinary playback.

## Goals / Non-Goals

Preserve selected Zak lines and audible readers in an isolated audition snapshot. Check the generated control path and verify audio with a controlled null-engine fixture.

## UI scope

No visible change. Audition uses existing Score selection and transport actions.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Audition — When the user auditions a Zak line and a sound driven by that channel, the captured signal follows the selected control and unrelated placements stay silent.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
