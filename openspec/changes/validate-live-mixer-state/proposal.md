## Why

A rejected edit or a failed writer can affect later mute, Send and rack decisions. Lost state must not open a previously muted strip.

## What Changes

The portable model SHALL validate gate, route and rack projections before updating retained playback state. Unavailable shared state MUST yield a distinguishable failure without guessing a control value.

## Capabilities

### Modified Capabilities

- `csd-generation` — Consistent live mixer projection.

## Impact

Phase 214e affects playback fault handling. Preserve project XML, editing semantics and ordinary playback. No new engine commands.
