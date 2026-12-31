## Why

Physical MIDI currently uses a handwritten macOS adapter. Future native services need a repeatable way to compare portable options and document what works on each desktop.

## What Changes

- Prefer maintained cross-platform implementations and require a technical reason for direct platform bindings.
- Record native exceptions, fallbacks and verification gaps in a source-linked inventory.

## Capabilities

### Modified Capabilities

- `rust-development` gains a platform service review for new or materially changed integrations.

## Impact

Guidance and documentation only. No device, engine, UI, release or dependency changes.
