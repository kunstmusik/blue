## Why

Replace custom MIDI message delivery with an optional native service that can be qualified independently on each desktop.

## What Changes

- Implement a feature-gated input service with opaque identity, loss and overflow handling and connection retirement.
- Connect the opt-in GPUI feature to managed Project Audio and test stale sessions and held releases.
- Verify distribution, platform and no-feature boundaries. Add native CI checks and record hardware and OS gaps.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Opt-in native MIDI device adapter.

## Impact

Prefer midir for port discovery and input. Keep the mapping in blue-data and the managed session in GPUI. Blue-host owns the callback lifetime and bounded queue. Use native loss observation where midir lacks a disconnect signal. An address can be recycled between polls. Never silently reconnect. Keep the existing CoreMIDI configuration available until physical comparison. Test Linux with ALSA development headers and Windows with its native backend separately from managed playback. Leave loss-unsafe paths unavailable. Windows engine IPC remains separate.
