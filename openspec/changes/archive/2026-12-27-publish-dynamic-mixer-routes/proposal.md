## Why

An ordinary route in Blue can be edited while playing, but the Rust companion binds its bus and Send owners to the startup document. A newly added return or parallel Send cannot be heard until replay. The Electron workflow in specs/132-dynamic-mixer-routing already allows these edits on the same pass.

## What Changes

- Qualify an additional stereo routing profile using the native schedule and chain opcodes. Separate reversible document keys from run-local slots and incarnations.
- Give the host sole authority to publish a qualified route against confirmed owners. Keep existing fixed routing, Master processors and ordinary renders available.
- Exercise the profile directly on the managed engine before enabling desktop selection in Phase 269.

## Capabilities

### Modified Capabilities

- `csd-generation` — portable route planning and dynamic Send and return execution.
- `host-execution` — bounded ownership and publication on one managed pass.

## Impact

Rust model, generated companion CSD, managed host and controlled capture tests. No new commands in blue-engine. No XML or ordinary render change.
