## Why

The installer and seven targeted simulations leave desktop and real-engine integration gaps on Windows.

## What Changes

- Extend Windows desktop checks while preserving the existing smoke set and reporting counts.
- Configure authenticated Windows engine integration with serial test selection, result checks and teardown.
- Check workflow structure, exercise success and failure paths and record remaining Windows gates.

## Capabilities

### Modified Capabilities

- `rust-development` — Windows desktop and loopback verification.

## Impact

Build and test workflow coverage only. There are no changes to Windows distribution or runtime behavior.
