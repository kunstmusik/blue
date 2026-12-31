## Why

A composer can save several Sends on the same tap, but the shared startup layout currently stops at one. Replaying that project should not require rebuilding the chain during performance.

## What Changes

Verify ordered manual Sends in shared playback, including repeated destinations and distinct disabled and zero-level entries. Keep effect and automation changes independent.

## Capabilities

### Modified Capabilities

- `csd-generation` — Admit and control eligible saved Send chains in their authored order.

## Impact

Portable routing model and controlled host playback verification. No new runtime, system services or permissions.
