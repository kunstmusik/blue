## Why

Cutting a processor whose movement has not yet taken effect should silence that processor without sending earlier blocked edits to the engine.

## What Changes

- Recognize the exact authored sequence and construct isolated routing images without editing history.
- Distinguish removing the unavailable insertion from correcting it. Retain ordinary independent and group placement behavior.

## Capabilities

### Modified Capabilities

- `project-editing` — Project a superseding removal and its eligible successors.

## Impact

Portable placement proof and model tests. No new XML, command, protocol or automatic retry.
