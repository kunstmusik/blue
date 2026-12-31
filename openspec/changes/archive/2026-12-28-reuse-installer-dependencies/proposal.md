## Why

The installer jobs missed the release cache on Ubuntu. AppImage extraction also left a tree inside the supposedly empty profile during both recent verification runs.

## What Changes

Separate extraction scratch from the checked profile. Reuse dependency-aware native build inputs while preserving fresh release builds, artifact checks, downloadable per-commit installers, existing push and pull request triggers and superseded pull request cancellation.

## Capabilities

No change to published requirements. Apply the Rust development verification contract.

## Impact

Check cold and warm behavior and invalidation, reject a probe that writes to the profile and retain verification of the installed payload and extracted AppRun on Linux. Distinguish workflow simulations from hosted package results.
