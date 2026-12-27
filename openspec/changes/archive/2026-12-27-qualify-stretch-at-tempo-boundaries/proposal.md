## Why

Phase 209b measured concurrent scheduled stretching on a fixed clock. The ordinary multi-tempo checks established compilation, leaving the sound and timing of a stretched pass between two tempo changes unmeasured.

## What Changes

- Exercise Sync and Re-Pitch from the end of a tempo step or ramp until the next step. Compare live Electron TypeScript and Rust offline renders with independent timing and pitch expectations.
- Move either change slightly into the excerpt to verify refusal. Preserve the fixed-clock restriction on prepared scheduling.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` requires evidence for both accepted and rejected stretch boundaries.

## Impact

Extend the existing opt-in offline comparison and portable tests with one synthetic project. No change to the runtime, project format, engine protocol or release defaults.
