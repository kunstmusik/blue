## Why

Pattern rows generate a temporary source once and copy its events. The compiler currently refuses both controlled Audio and controlled Both sources. Overlapping steps need independent private envelopes and unambiguous source ownership.

## What Changes

Use the verified occurrence allocation from 205a for direct Machine sources on Pattern rows. Add controlled Audio and controlled Both support. Keep these voices compiled-only, without live editor bindings. Do not change the Pattern editor, serialized source offset or outer trigger grid.

## Capabilities

### Modified Capabilities

- `csd-generation` — The compiler will schedule direct controlled Audio and Both Machine sources for eligible Pattern steps using the row’s effective timing and gates.

## Impact

Phase 205b affects the shared native and WASM implementation and its desktop consumers. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
