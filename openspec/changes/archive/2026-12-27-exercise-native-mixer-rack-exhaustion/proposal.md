## Why

A logical token refusal does not test the native processor pool. A draining processor can leave no rack available before an expiry block finishes.

## What Changes

Use the real cold compiler and a silent 16-rack fixture. Measure refusal with one draining rack, inside the expiry block, and successful explicit recovery with a fresh token after that block completes.

## Capabilities

### Modified Capabilities

- `host-execution` — Capacity recovery at the native Mixer rack boundary

## Impact

Check that the confirmed mix, active owners and audio samples survive refusal. Cover a bypassed reservation and cancelled preparation. Keep the production Rust insert limits and distinguish processor capacity from compilation or token limits.
