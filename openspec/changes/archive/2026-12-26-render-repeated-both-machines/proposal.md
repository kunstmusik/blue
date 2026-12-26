## Why

A Machine can repeat itself or inherit repetition from a PolyObject. The current repeated flag rejects Both output with controls. Treating all occurrences as a copy of the first event risks sharing private automation or suppressing one output.

## What Changes

Support controlled Both Machines with their own repeat behavior or directly inside a repeating PolyObject, including classic repeats and a clipped final repeat. Keep pattern rows for 205b. Preserve existing manual control ownership and Machine Test.

## Capabilities

### Modified Capabilities

- `csd-generation` — The compiler will schedule controlled Both Machines repeating themselves or placed directly inside repeating PolyObjects with isolated occurrence timing and bounded expansion.

## Impact

Phase 205a affects the shared native and WASM implementation and its desktop consumers. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
