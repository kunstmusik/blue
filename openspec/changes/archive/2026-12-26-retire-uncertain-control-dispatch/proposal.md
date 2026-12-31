## Why

A failed worker can leave shared permission or dispatch state inconsistent. Continuing to use it risks a change after revocation or a second playback request.

## What Changes

Retire compromised control replies, recheck authorization around picker responses and require positive evidence before reporting a request as unsent or starting a fallback.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Control dispatch integrity.

## Impact

Phase 214c is scoped to existing MCP permission, launcher and project playback paths. It grants no new permissions. Preserve local command behavior and the existing wire format.
