## Why

The migration corpus sometimes stalls before parsing XML on macOS. The Node parent is blocked in its synchronous subprocess loop while the Rust reader waits for input. A silent hang can leave a release check unfinished.

## What Changes

Bound the existing native test reader invocation, deliver input while draining output and fail visibly when transport fails. Keep the same originals, TypeScript comparisons, WASM checks and expected results.

## Capabilities

Tooling only. This change does not alter product requirements.

## Impact

Phase 228 affects the repository's test-only corpus harness and its tests. It adds no desktop process, production Node dependency, host service or change to project contents.
