## Why

The note preview should use the selected object and a project-specific interpreter grant.

## What Changes

- Evaluate only the selected Python or Clojure object and its enabled On Load in an authorized Java Test session.
- Start fresh per invocation and retire on completion, cancellation or failure.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Java score test lifetime.

## Impact

Use the existing project-scoped blue-host Java helper, including managed pipes and cancellation. Electron initializes more project state. The selected-object boundary prevents unrelated code execution. Keep external commands and audio unavailable.
