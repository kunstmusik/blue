## Why

The Rust desktop checks and installer builds already share branch entry points. A green push to codex/rust-gpui could still miss the native build and legacy Score failures seen in run 52440585136. The audio workflow ran separately and only checked Rust loopback on Windows.

## What Changes

Call the existing acoustic workflow from the PR and development workflows alongside the desktop checks and test installers. Exercise the Rust client with stock Csound on all three hosts. Preserve manual audio dispatch, release boundaries and live reference coverage.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-development` adds automatic silent native audio coverage for desktop branches.

## Impact

Read-only GitHub Actions jobs, workflow validation and contributor documentation. Additional runner time for Rust audio checks. No release, runtime or project format changes.
