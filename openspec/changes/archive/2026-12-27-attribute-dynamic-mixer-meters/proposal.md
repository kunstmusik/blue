## Why

New Subchannels can carry sound, yet the startup meter layout has no identity for their readings. A reused slot must not display the peak of a previous Subchannel.

## What Changes

- Read only current Subchannel observations from the existing event messages and map their slot and incarnation through acknowledged graph ownership.
- Show the matching Subchannel peaks without clearing unrelated compiled strips. Normalize meter values using the effective Csound full scale.

## Capabilities

### Modified Capabilities

- `host-execution` — Accept confirmed new Subchannel meter messages.
- `desktop-workbench` — Attribute and retire peaks per sounding owner.

## Impact

Existing Rust engine event handling, new Subchannel metering and Mixer projections. No new request, engine protocol, persisted model or permission.
