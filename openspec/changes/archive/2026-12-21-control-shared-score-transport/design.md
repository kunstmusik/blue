## Context

Playing the Score and launching Clips should share one managed session.

## Goals / Non-Goals

Preserve the verified shared Score and Clips owner when stopping a supported powered performance. Verify parked stop, replay, stale requests and teardown using real audio.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use existing sequenced shared control and observed native run ownership. No automatic selection of unrelated graphs, new protocol, script execution or external services. Stop on teardown and reject invalid or stale ownership. Keep unsupported profiles explicit.

## Risks / Trade-offs

Powered stop — When Stop is requested in a supported powered run, the same graph parks and replay has fresh run authority.

Ownership — When a callback refers to a previous run, it cannot change the new transport.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
