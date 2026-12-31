## Why

A running Clip should be able to keep its held note through a deliberate instrument update. Launching another engine for an update would lose voice and Mixer continuity.

## What Changes

Admit a verified shared Orchestra companion in the existing host session. Allow explicit source replacement for a qualifying numeric GenericInstrument. Keep existing playback available when the optional companion is unsupported before startup.

## Capabilities

### Modified Capabilities

- `host-execution` — Use acknowledged instrument revisions for future attacks during shared playback.

## Impact

Rust host protocol, focused tests and controlled audio. No additional host permission, device usage or script evaluation. Desktop UI follows separately.
