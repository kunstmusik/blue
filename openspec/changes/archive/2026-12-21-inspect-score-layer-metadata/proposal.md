## Why

MCP summaries cannot inspect an individual layer.

## What Changes

- Expose bounded paginated metadata for committed direct objects of a requested layer via the existing authenticated MCP service.
- Test invalid requests, half-open beat ranges, Track ordering, redaction, pagination and unchanged authorization.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Read-only Score layer inspection.

## Impact

Compare packages/blue-app/src/main/mcp-tools.ts. Preserve the shared queue and credentials. Exclude writes, runtime control and script execution.
