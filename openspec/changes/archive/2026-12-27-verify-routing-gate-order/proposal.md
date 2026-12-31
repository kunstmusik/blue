## Why

Every audible Send and strip output must use the intended gate. A missing gate can currently panic and a surplus could hide a change in ordering.

## What Changes

- Require complete consumption of the ordered gates on routed graph preparation.
- Diagnose missing and extra gates before any candidate is published.

## Capabilities

### Modified Capabilities

- `csd-generation` — Exact consumption of routed Mixer gates

## Impact

Portable routing validation. Keep the existing gate algorithm and native protocol. No change in the sound of a valid graph.
