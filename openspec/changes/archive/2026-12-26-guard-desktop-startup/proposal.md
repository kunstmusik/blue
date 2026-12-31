## Why

The explicit-quit desktop can stay alive without a usable window when all startup opens fail. Its saved remote controls can already be listening. Unix termination currently bypasses service cleanup.

## What Changes

- Observe launch window results, distinguish partial success and unwind an unusable startup.
- Start saved controls only after a window exists. Bound termination and preserve recovery and render safeguards.

## Capabilities

### Modified Capabilities

- `desktop-workbench`: initial window failure and terminal service shutdown.

## Impact

GPUI launch, application services, Unix signal handling and headless tests. Engine child ownership and restart decisions have separate changes.
