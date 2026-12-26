## Why

A compromised control queue or lost observation can otherwise look like an ordinary edit that can wait for replay. Reapplying it risks a duplicate write or a stale preview.

## What Changes

The desktop SHALL retire a live run with untrusted playback state and prevent its controls, observations and pending work from affecting subsequent playback.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Retirement of untrusted live playback state.

## Impact

Phase 214e affects playback fault handling. Preserve project XML, editing semantics and ordinary playback. No new engine commands.
