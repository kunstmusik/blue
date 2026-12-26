## Why

A Machine in Audio output can have an explicitly unsupported score timing value in Electron. Rust refuses that XML even though its playback path never uses the inactive transform. Historical Sound becomes an Audio Machine through the same migration.

## What Changes

Retain inactive timing and its repeat point across project and resource loads, then match Electron when a later edit activates score output. Keep direct active input, competing representations and unrelated classes guarded.

## Capabilities

### Modified Capabilities

- `project-xml` — Migrate unsupported timing on Audio Machines and legacy Sounds without transferring it to active score output.

## Impact

Phase 226 affects portable Score XML, configuration history and differential tests. It leaves the runtime, UI controls, permissions, dependencies and release selection unchanged.
