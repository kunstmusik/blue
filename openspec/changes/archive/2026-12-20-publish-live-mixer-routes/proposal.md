## Why

An output routing edit currently stops playback. The user needs to hear compatible edits while listening.

## What Changes

Reassign a channel output between eligible fixed mixer destinations. Preserve a complete acyclic graph and the playing score during publication.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Qualify live-mixer-routing-v1 startup and revision dependencies.
- `desktop-workbench` — Deliver committed edits through the running Player.

## Impact

Phase 102 affects the Rust model, native host, desktop playback and tests. Preserve project XML, portable exports, ordinary generation and Electron release defaults.
