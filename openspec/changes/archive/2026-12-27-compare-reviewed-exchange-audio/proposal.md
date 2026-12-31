## Why

The reviewed example exchange checks both edited saves and generated CSD. The desktop example measurements exercise a separate Master edit. Neither comparison establishes that the actual exchanged Score changes reach the expected audio.

## What Changes

- Add an opt-in offline comparison of the two reviewed exchanges against live TypeScript, native Rust and Node WASM.
- Gate execution on the source digests, verified exchange and exact disk CSD. Compare the complete stereo samples and check the effect of each edit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` gains an offline check for the reviewed edited handoffs.

## Impact

Test harness and documentation only. No change to production execution, generation, permissions, routine verification or release defaults.
