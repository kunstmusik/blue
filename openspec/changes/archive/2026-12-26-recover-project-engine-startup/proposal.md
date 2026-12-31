## Why

A transient endpoint startup failure currently ends Project Play. The composer needs a safe way to recover without re-running project scripts or duplicating a performer.

## What Changes

Expose a single automatic retry of a timed-out private endpoint after confirmed teardown. Offer one explicit restart, sanitized diagnostics and cancellation for recoverable project startup failures.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-workbench` — bounded recovery before engine admission during Project Play.

## Impact

Native engine worker startup, Player and Workbench prompts. No protocol, file format, new execution authority or packaging changes.
