# Pin example CSD generation

## Why

A supported project can regress while another starts generating, leaving both coverage totals unchanged. A CSD with lost notes can still contain the score header.

## What Changes

- Check every example path, its source digest and the host-free Node WASM result. Compare both complete output profiles or the first runtime diagnostic.
- Preserve read-only scans and the existing separately reviewed TypeScript comparisons. Make baseline changes reviewable without writing to the examples.

## Capabilities

### New Capabilities

### Modified Capabilities

- `csd-generation` will verify each bundled project's result independently.

## Impact

Only the portable verification harness and its tests change. The compiler, desktop, TypeScript execution allowlist and release inputs stay unchanged. The GPL-3.0-or-later test harness records paths, hashes and diagnostics. All licensed compositions stay in place.
