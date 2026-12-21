## Context

On macOS a partial HTTP body delayed a second ping by almost three seconds.

## Goals / Non-Goals

Bound simultaneous local MCP work and allow an independent request to progress past one stalled client. Measure ping and shutdown with and without a partial body. Check saturated cancellation and preserve existing authorization.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use a fixed number of workers with the standard cross-platform loopback listener, bounded bridge and existing cancellation. Keep protocol, credential and project checks. No additional platform bindings. Verify native behavior on macOS and track other platforms independently.

## Risks / Trade-offs

Progress — When one client stalls in a partial request, a second valid ping can finish before the first client releases its connection.

Teardown — When the listener stops with partial requests, all workers retire and pending requests cannot retarget a new project.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
