## Why

Committing one effect while cancelling a preview on another can require two numeric writes at the same boundary. The current host transaction can stage just one. Sequential graph publications would expose intermediate sound.

## What Changes

- Give the host a bounded list of numeric port writes in a single Mixer transaction.
- Reject conflicting or malformed requests before preparation. Cancel the prepared revision if staging fails. Retire the pass when cancellation is uncertain.

## Capabilities

### Modified Capabilities

- `host-execution` — Stage multiple numeric values without exposing a partial Mixer revision.

## Impact

The Rust host continues to use the native scoped numeric protocol and the existing ordinal-zero port. No additional processor type or gesture is enabled by this change.
