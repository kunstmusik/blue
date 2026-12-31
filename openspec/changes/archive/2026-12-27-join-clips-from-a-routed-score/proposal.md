## Why

The Score-first launcher currently sends every Mixer project to the ordinary writer. An eligible project should be able to retain its graph and launch a Clip on the same pass.

## What Changes

- Determine safe Score-first admission and fallback.
- Keep launcher and routing handoff tied to the same run.
- Capture Score, join, return, stopping and refusal.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Launch Clips from a routed Score

## Impact

Existing Rust desktop-workbench behavior, tests and delivery evidence. Keep XML, public project editing contracts and ordinary engine plans compatible.
