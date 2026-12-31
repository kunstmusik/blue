## Why

During a sustained Clip, adding an independent path should preserve the earlier automated sound even if the Score joins.

## What Changes

- Keep a held Clip active across safe parallel changes.
- Defer incompatible routing and preserve manual handback, mute and Undo.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Change a parallel route under shared automation

## Impact

A pending switch or delayed response could otherwise publish a deferred level or silence the prior path. Keep existing project XML, disk rendering, grants and editing history unchanged.
