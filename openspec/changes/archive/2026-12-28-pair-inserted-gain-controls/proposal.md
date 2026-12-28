## Why

An automated effect admitted into a running Score currently has one writer. Releasing it to manual control later needs a way to distinguish an instantaneous curve sample from a fixed value that must ramp. Installing this capability up front preserves the processor and its state.

## What Changes

- Reserve gain and mode definitions together on the same inserted owner, starting in automatic mode.
- Keep edits to an existing curve on that owner and verify both definitions before changing either.
- Remove both definitions after definitive non-adoption or confirmed removal. Stop using an uncertain pass.
- Keep manual release unavailable in this change.

## Capabilities

### Modified Capabilities

- `host-execution` — Keep a private inserted gain and mode pair together.

## Impact

Rust host, scripted peers and guarded engine tests. No protocol or desktop command addition.
