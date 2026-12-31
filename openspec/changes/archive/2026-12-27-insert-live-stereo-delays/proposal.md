## Why

A composer can move a ringing delay that was present when Play started. Inserting the same delay into an empty Master Post chain still requires replay. Restoring a removed delay also needs fresh processor memory, even while the old echoes fade. This is the stateful insertion slice of [Phase 263](../../roadmap.md#dynamic-mixer-gesture-parity).

## What Changes

- Generate a private stereo instrument for the previously qualified two-tap cross-feedback delay when it enters a running Master Post chain. Keep the startup Opcode path for existing delays.
- Keep each surviving processor through moves and bypass. Restore settings with fresh memory after confirmed removal. Decline changed definitions, incompatible clocks, unsafe dependencies and exhausted capacity without disturbing the last acknowledged mix.
- Exercise existing insertion, duplication, bypass, Cut, Delete and history paths. Compare timed audio with an independent reference and check the fresh saved order separately.

## Capabilities

### Modified Capabilities

- `csd-generation` — Extend qualified live Mixer projections with bounded stateful insertion, retirement and restoration.

## Impact

This changes the portable live Mixer projection and the native host's existing fixed and routed revision checks. Ordinary CSD, project XML, the engine protocol and desktop commands stay unchanged. Other effect bodies, new writer bindings, changing a surviving delay definition, cross-strip routing and broader shared-session acceptance remain separate work in the [gesture inventory](../../specs/desktop-workbench/live-mixer-gestures.md).
