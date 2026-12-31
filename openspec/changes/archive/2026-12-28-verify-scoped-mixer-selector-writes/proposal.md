## Why

The Rust host currently prepares numeric Mixer controls. Before adding selector support, prove the native engine stages the selector and gain together on a retained processor, including when the change is abandoned.

## What Changes

Add a silent stock Csound comparison under the native engine test target. Distinguish equal-length file names by their content without reading a file. Check the first block, cancellation and stale writes.

## Capabilities

### Modified Capabilities

- `host-execution` — Verify native scoped string and numeric controls at a common adoption boundary.

## Impact

Test and evidence only. Rust transport and application integration remain subsequent work. No authority to read media.
