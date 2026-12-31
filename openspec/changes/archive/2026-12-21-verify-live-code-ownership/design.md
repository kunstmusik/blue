## Context

A queued evaluation can outlive the editor or performance that requested it.

## Goals / Non-Goals

Keep evaluation scoped to the initiating editor and active Project Audio run. Verify stale evaluation withdrawal, rejection and performed audio with a controlled engine fixture.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Retain user-initiated evaluation and existing trust settings. Do not add a new execution service or broaden project permissions.

## Risks / Trade-offs

Stopped run — When a new run replaces the requested session, the queued evaluation cannot target the new session.

Accepted code — When an authorized evaluation reaches the intended run, the controlled engine output reflects that edit.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
