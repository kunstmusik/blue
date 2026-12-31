## Why

Closing a modal during authentication must not authenticate a later window. Private results must stay bound to the account and attempt that requested them.

## What Changes

- Retire abandoned sign-in attempts without losing accepted writes or reconciliation data, and isolate private results by account identity and session.
- Verify cancellation, account transitions, sign-out, uncertain writes and reopen on controlled local fixtures.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Blue Share account lifetime and result isolation.

## Impact

Use native request tracking, ordered worker retirement and transient accounts. Keep public browse data independent. No production sign-in, publication, removal or traffic. Production qualification requires a separate decision.
