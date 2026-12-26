## Why

After Audio Layer conversion the original #770 project still fails on a descending pair of Java BSB envelope points. Sorting or flattening them would change the authored segment.

## What Changes

Verify the Java order and TypeScript conflict with a synthetic case. Limit acceptance to typed widget points with an actionable warning. Check native and WASM stable saves of the original and synthetic input. Test standalone resources, diagnostics, signed substitution and atomic failure without executing project code.

## Capabilities

### Modified Capabilities

- `project-xml` — Preserve explicit Java BSB envelope traversal.

## Impact

Phase 209e covers native and WASM XML loading. Preserve source files, host permissions and release defaults. No execution of project code.
