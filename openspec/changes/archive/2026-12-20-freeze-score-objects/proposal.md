## Why

Render a selected placement to project-local audio while keeping the exact authored object recoverable.

## What Changes

- Select a supported Score object, freeze it to a new project-local WAV and play the retained wrapper.
- Verify references, XML reload, time mapping, cancellation, history, unsupported inputs and stale publication.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Freeze and Unfreeze Score objects.

## Impact

Use the managed offline worker, explicit project audio root and one reversible typed operation. Restrict initial rendering to supported single top-level placements and leave audio intact on undo. No implicit global processing or media access.
