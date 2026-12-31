## Why

Phase 330 found that extracting a render planner helped contributors rerun isolated tests, but deferred desktop relinking. Before considering a broader split, measure whether the same tradeoff holds for history and metering together.

## What Changes

- Compare a clean export of the desktop with a disposable variant that places project history, retention and the meter pass in one unpublished GPUI-free library.
- Measure both the focused loop and the subsequent desktop work. Check the test inventory, feature graph and extra API surface before recommending a direction.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. Existing Rust development and desktop verification requirements apply to both configurations.

## Impact

Only maintainers use this experiment. Keep measurements and a recommendation in OpenSpec. Leave the shipped package, workflows, project format, playback behavior and dependencies unchanged.
