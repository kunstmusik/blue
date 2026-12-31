## Why

Resizing several layers individually breaks visual comparisons across a dense Score.

## What Changes

Phase 199b. Add explicit single, selection and group height scopes, custom values, group defaults and a cancellable resize preview. Keep pattern rows fixed.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Add explicit single, selection and group height scopes, custom values, group defaults and a cancellable resize preview.
- `project-editing` — Validated height batches and reversible defaults.

## Impact

GPUI Score, interaction tests, portable operations, WASM wrappers and live comparison fixtures. Preserve the existing XML format, project permissions and release defaults.
