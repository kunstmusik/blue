## Why

The package copy of soundObjects/tracker.blue opens and generates CSD, but its Global Score uses `t0 132`. Ordinary Play rejects the compiled clock before progress because the project reader requires whitespace after the opcode.

## What Changes

- Read compact numeric Global Score tempo tables for ordinary transport and engine planning. Preserve the text through generation and canonical reload.
- Derive automation ramps and jumps from the same validated clock. Keep malformed or competing clocks out of engine plans.
- Cover Csound import through the shared parser and retain the separate scheduled and project-map override policies.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — qualify compact ordinary clocks and preserve generated output.

## Impact

Portable Rust, native and WASM comparisons, and the opt-in desktop example workload. No XML or engine protocol changes. Original work within existing license scopes.
