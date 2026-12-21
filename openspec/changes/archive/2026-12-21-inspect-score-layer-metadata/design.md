## Context

MCP summaries cannot inspect an individual layer.

## Goals / Non-Goals

Expose bounded paginated metadata for committed direct objects of a requested layer via the existing authenticated MCP service. Test invalid requests, half-open beat ranges, Track ordering, redaction, pagination and unchanged authorization.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Compare packages/blue-app/src/main/mcp-tools.ts. Preserve the shared queue and credentials. Exclude writes, runtime control and script execution.

## Risks / Trade-offs

Inspect — When a client selects a valid layer and beat window, the response orders objects by time then authored order and excludes code bodies.

Invalid locator — When the layer cannot be resolved, no other layer is substituted.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
