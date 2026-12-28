## Why

Phase 324 needs a repeatable baseline before changing Cargo features, test binaries or installer caching. Local feedback time, total CI work and time to a downloadable package answer different questions.

## What Changes

- Distinguish focused, component, full integration and release checks in contributor guidance.
- Record local observations and existing CI job durations with their coverage and limitations. Preserve all verification and installer jobs.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-development` requires reproducible evidence for verification cost comparisons and preserves applicable checks at integration.

## Impact

Contributor guidance and Rust development evidence only. No change to product behavior, dependencies, workflows, release defaults or timing gates.
