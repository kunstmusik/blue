## Why

A saved Subchannel strip has a compiled control channel. Giving its automation to a dynamic Send writer would lose the channel identity and create a competing writer.

## What Changes

Qualify a saved level with two automated Sends at launch. Preserve the compiled binding through matching shared refreshes, without granting permission to write arbitrary channels.

## Capabilities

### Modified Capabilities

- `host-execution` — Bind saved Subchannel level to the shared clock.

## Impact

Portable eligibility, host session ownership, an opt-in native engine protocol capability and controlled desktop integration. Keep unsupported configurations explicit.
