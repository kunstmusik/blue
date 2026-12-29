# Exercise the native launcher on Windows

## Why

The offline Rust launcher has a macOS rehearsal. Windows has a provisioned desktop graph in CI but no check that the launcher finds the pinned compiler and runs a real test.

## What Changes

Compile and exercise the launcher after the Windows desktop suite. Require an explicit named test pass and verify workflow wiring.

## Capabilities

This verifies existing Rust development requirements.

## Impact

The Windows job gains a small Rust compilation and filtered Cargo invocation. Keep the launcher optional for developers.
