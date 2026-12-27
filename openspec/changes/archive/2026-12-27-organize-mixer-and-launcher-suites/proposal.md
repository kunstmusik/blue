## Why

The inline live Mixer and launcher suites obscure the playback code they test. The silent Clips fixture also derives its temporary directory solely from a timestamp and process ID, allowing concurrent tests to collide.

## What Changes

- Extract the substantial suites under their existing module names and retain the behavior-based children.
- Record the convention in the root guidance without imposing a numerical cutoff.
- Create private test directories atomically, handle existing names without removing them and test concurrent allocation.

## Capabilities

### Modified Capabilities

- `rust-development` — Maintainable Rust test organization

## Impact

Contributor guidance, desktop tests and blue-host silent test fixtures only. No runtime or public API change.
