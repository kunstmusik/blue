## Why

A failed helper must release its caller without disclosing input or replaying uncertain writes. Guard the reviewed Node dependency boundary.

## What Changes

- Exercise slow helpers, rapid requests, cancellation, restart, flooding and failure without credentials or XML in diagnostics.
- Check malformed option lengths, shutdown and poisoned waits while preserving the 4.3.5 pin.
- Audit Node entry points, dependencies and packaged artifacts with positive and negative cases.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-development` — Bounded desktop host failures.

## Impact

Retain the existing worker until measurements show contention. Drain stderr concurrently into bounded categories. Check the existing helper exceptions, build commands and artifacts using repository tooling. Fail closed on malformed ZeroMQ values and wake the layout writer even when its queue is poisoned.
