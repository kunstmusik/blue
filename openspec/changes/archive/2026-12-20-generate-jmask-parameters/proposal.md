## Why

A JMask field needs deterministic generator and modifier order and independent per-render state.

## What Changes

- Sample each generator in Electron field order and apply enabled mask, quantizer and accumulator in sequence.
- Exercise the legacy and current mode, seeded and deterministic output, and bounded failure.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — JMask generation pipeline.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
