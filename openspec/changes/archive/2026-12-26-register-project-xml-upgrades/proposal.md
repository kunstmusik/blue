## Why

The portable loader has version checks intertwined with graph normalization, and the project writer and CSD banner use the same version token. A new migration could silently change the file contract or the generated score.

## What Changes

Give the project format its own version and ordered, statically registered upgrade steps. Separate always applicable structure checks and shared resource readers. Pin the prior transformations, including conflicts and preview releases, across native and WASM.

## Capabilities

### Modified Capabilities

- `project-xml` — Ordered upgrades and project format policy.

## Impact

Phase 219a affects portable loading, XML writing and regression coverage. Keep the existing Electron output format, CSD and WASM wire contracts. No automatic disk writes.
