## Why

Saved MIDI input preferences are absent from the desktop.

## What Changes

- Persist MIDI input choices separately from the active connection and require explicit discovery and reconnection.
- Test disabled, unavailable and same-name inputs, draft cancellation and held-note release.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Remember MIDI device choices.

## Impact

Use backend identity separately from display names. Keep scan lifetimes and existing connection ownership. No hidden enumeration or automatic connection.
