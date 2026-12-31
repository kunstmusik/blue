## Context

Shared library changes can be lost if clients disagree on payload identity or allow recovery in the presence of an active peer.

## Goals / Non-Goals

Preserve the shared Electron SQLite contract across supported resource edits and XML exchange and refuse recovery during active use. Compare exported artifacts through Electron and the GPUI repository helper on disposable profiles. Test a concurrent write, a stale edit, active recovery refusal and subsequent reopening.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use only disposable data and the existing live reference test harness. Existing storage, migrations, locks and helper operations remain unchanged.

## Risks / Trade-offs

Concurrent users — When an Electron peer or GPUI helper is writing a library, another client cannot reset the underlying store and a stale save cannot discard the write.

Exchange — When a user exports supported resources through either client, the equivalent XML contains the same payloads and can be read by the other client.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
