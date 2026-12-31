## Why

A channel titled Lead can still belong to instrument 1. The compiled CSD resolves that association but the shared routing check currently requires the channel title to be 1, losing live editability after reopen.

## What Changes

- Resolve the explicit instrument association before considering a historical name-only match. Keep missing, conflicting and ambiguous source ownership out of the optional live companion.
- Prove a renamed source from XML in saved routing and active playback. Preserve the current set of supported manual layouts and underlying CSD semantics.

## Capabilities

### Modified Capabilities

- `csd-generation` — Use the instrument association for a shared Mixer source

## Impact

A name matching an unrelated assignment is unsafe evidence of ownership. Keep explicit conflicting associations out of the live companion even for an otherwise matching display name. Preserve project XML, startup CSD, typed history and existing runtime grants.
