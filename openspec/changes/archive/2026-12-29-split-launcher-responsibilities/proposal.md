## Why

The 3,574-line desktop launcher module combines UI admission, Score handoff, startup fallback, live engine operations and result projection. A maintainer tracing a delayed Stop or stale launch must separate several owners by hand.

## What Changes

- Group command admission, Player coordination, preparation and execution in ordinary private Rust modules. Reuse the refresh worker and its existing session channel.
- Retain current test identities, visibility outside the launcher, rejection behavior and shutdown ordering.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. Phase 366 only reorganizes existing code.

## Impact

Only the Rust desktop engine launcher changes. Composers retain current Clips, Score, audition, input and Mixer behavior. No project data, protocol, platform service or packaging changes.
