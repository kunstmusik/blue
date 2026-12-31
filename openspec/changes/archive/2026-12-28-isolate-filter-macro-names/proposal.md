## Why

An embedded Csound opcode and a project macro can share the same name. Confusing the two can silence or double a channel, or make a filter unplayable. Electron exercises both meanings in a single stereo effect.

## What Changes

Extend the qualified numeric startup source and private Master Post filter. Allow a single same-named decimal macro to scale the local filter result and the dry right input independently. Retain the previous mix if the macro, owner, code or clock fails validation.

## Capabilities

### Modified Capabilities

- `csd-generation` — Resolve the macro and opcode separately when inserting and restoring an isolated filter.

## Impact

Portable qualification, desktop queue tests, host capture and native/WASM comparison with the existing TypeScript compiler. No new runtime or XML representation.
