## Why

The shared scheduler and the live Mixer each require an exact match to the compiled program. Routing must be bound to the final shared startup after the input and launcher code has been added.

## What Changes

- Retain the compiler-owned Mixer layout through shared assembly.
- Prepare and validate a routing companion for an exact final graph.
- Test order, changed input, tampered startup and existing fallback.

## Capabilities

### Modified Capabilities

- `csd-generation` — Prepare dynamic routes for a shared Clips graph

## Impact

Existing Rust csd-generation behavior, tests and delivery evidence. Keep XML, public project editing contracts and ordinary engine plans compatible.
