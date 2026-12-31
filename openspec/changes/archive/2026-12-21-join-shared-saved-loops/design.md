## Context

Starting a saved loop as a later command can miss the first crossing.

## Goals / Non-Goals

Install a valid saved loop at initial shared publication and preserve it across eligible Score and Clip joins. Exercise a nonzero range with actual loop crossings, overrides, joining and release.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use existing sequenced shared control and observed native run ownership. No automatic selection of unrelated graphs, new protocol, script execution or external services. Stop on teardown and reject invalid or stale ownership. Keep unsupported profiles explicit.

## Risks / Trade-offs

Saved range — When a supported project with a saved loop starts, the first crossing observes both loop endpoints.

Ownership — When a callback refers to a previous run, it cannot change the new transport.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
