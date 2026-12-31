## Why

Freeze isolates each render target twice on the UI thread. A failed isolation can replace earlier script needs with a project-wide estimate.

## What Changes

- Derive one ordered union of required permissions per valid Freeze attempt.
- Reject isolation failure before requesting access or starting work. Revalidate on prompt continuation.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Freeze authorization and cancellation.

## Impact

GPUI Freeze orchestration and desktop tests only. Project files, audio rendering, available permissions and host services remain unchanged.
