## Context

Closing a modal during authentication must not authenticate a later window. Private results must stay bound to the account and attempt that requested them.

## Goals / Non-Goals

Retire abandoned sign-in attempts without losing accepted writes or reconciliation data, and isolate private results by account identity and session. Verify cancellation, account transitions, sign-out, uncertain writes and reopen on controlled local fixtures.

## UI scope

No visible change. Compare the existing Electron Blue Share dialog and account ownership against controlled fixtures. No layout changes.

## Decisions

Use native request tracking, ordered worker retirement and transient accounts. Keep public browse data independent. No production sign-in, publication, removal or traffic. Production qualification requires a separate decision.

## Risks / Trade-offs

Abandoned login — When a sign-in outlives its originating dialog, its result cannot authenticate the next dialog.

Account replacement — When a different user or a new session begins, private state from the prior account cannot populate the new view.

Unconfirmed publication — When the account closes before the receipt is known, the operation is not retried automatically and the correct account can reconcile.

## Constitution and license review

Original Rust changes in the existing scope. No helper additions, new credential storage, service traffic, licenses or dependency changes.
