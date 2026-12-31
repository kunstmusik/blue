## Why

Cutting a processor whose movement has not yet taken effect should silence that processor without sending earlier blocked edits to the engine.

## What Changes

- Apply the removal on the confirmed graph, protect pending moves and require exact confirmation before allowing a later resolution.
- Distinguish removing the unavailable insertion from correcting it. Retain ordinary independent and group placement behavior.

## Capabilities

### Modified Capabilities

- `host-execution` — Publish a superseding removal in an ordinary managed Score pass.

## Impact

GPUI live queue, status notice, simulated and silent playback checks. No new XML, command, protocol or automatic retry.
