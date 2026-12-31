## Why

Phase 403 missed five of twenty cancellation windows on the four-second render. A simulated click can arrive late, and an accepted request can leave the worker asleep until its next process poll. A protected destination alone cannot distinguish these cases.

## What Changes

- Wake an idle offline render worker when its job accepts cancellation.
- Receive Unix offline progress as bytes arrive and interrupt idle reads during teardown.
- Preserve the publication boundary, retirement and recovery checks.
- Measure input dispatch and child retirement separately on the original workload.

## Capabilities

### Modified Capabilities

- `host-execution` adds a wakeup requirement for cancellable offline work.

## Impact

Desktop offline worker, its tests and opt-in desktop audio measurements. No protocol or project change.
