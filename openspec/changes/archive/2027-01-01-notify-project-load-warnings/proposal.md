## Why

Compatibility warnings consume a permanent row above the editor tabs, displacing the Score for a successful load.

## What Changes

- Announce load warnings once in a transient toast with a View Messages action.
- Keep full diagnostics available in Output and restore the same dock geometry as a clean load.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — document-scoped project load messages.

## Impact

Desktop Workbench, geometry, project replacement and packaged Linux input checks. No change to warning classification, content, XML or save semantics.
