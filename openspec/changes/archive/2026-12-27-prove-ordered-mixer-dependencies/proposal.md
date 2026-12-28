## Why

A composer may move an effect immediately before an unavailable insert and paste more effects before the mover. Removing the unavailable insert leaves a valid chain, but the final order alone cannot prove which operations the running Score observed.

## What Changes

- Record the most recent explicit placement gesture on the current document revision only. Match a consecutive single paste, cross-strip move, dependent effect group and explicit removal using runtime identities.
- Provide one detached, read-only view of the move without the removed insert, at the original move revision. Reject gaps, replayed steps and unrelated edits.

## Capabilities

### Modified Capabilities

- `project-editing` — Prove a sequence of authored Mixer operations for an ordered projection.

## Impact

Portable Rust model and ordinary tests only. Existing project XML, edit commands, undo records and WASM and JavaScript wire formats remain unchanged. Playback admission, delivery and audio evidence belong to the separate Score change.
