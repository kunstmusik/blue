## Why

GPUI uses one Node helper for Unified Libraries and Blue Share. Adding another feature to that helper would increase the work needed to remove Node, even if the executable list stayed the same.

## What Changes

- Bound the existing exception by service responsibility and direct new desktop work to Rust.
- Ask authors and reviewers to account for runtime, build and packaging dependencies in the existing OpenSpec workflow. Preserve the live comparison tools.

## Capabilities

### Modified Capabilities

- `rust-development` gains a Node dependency policy for desktop changes.

## Impact

Contributor guidance and OpenSpec only. Existing builds, helper behavior, Electron releases and WASM consumers keep their current contracts.
