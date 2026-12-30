## Context

Independent editing and playback cases can miss stale state across save, reopen or cancelled output.

## UI scope

No visible change. Verification runs separately from ordinary product operation.

## Goals / Non-Goals

Check the same authored project through editing, playback and disk rendering. Identify direct setup, simulated GUI gestures, picker substitutions and device boundaries.

## Decisions

Exercise Welcome through authoring, timing, history and clean reopen.

Check Play, Stop, replay and measured disk output plus cancellation against disposable destinations.

Identify the real UI boundaries and all substitutions.

## Risks / Trade-offs

Keep untested combinations explicit. An isolated result does not establish native hardware or release acceptance.

## Constitution and license review

Reviewed Principles IV–VI before and after design. Original GPL-3.0-or-later work within the existing scope. No new runtime, build or packaging dependencies or new third-party material. Keep diagnostics opt-in and generated files outside source control.
