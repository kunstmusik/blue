## Context

Composers need local transport control and read-only inspection of the selected project from compatible clients.

## Goals / Non-Goals

Add opt-in OSC and MCP sections to Settings with explicit start and stop, preferred port, effective status and diagnostics. Route Electron OSC Score and Blue Live addresses through committed workbench commands. Provide an authenticated loopback MCP endpoint with session-only credentials and a read-only project summary. Never evaluate project code, write files or edit documents on an inspection request. Verify invalid input, unavailable projects, transport behavior, shutdown and restart in isolation. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/settings/OscSettings.tsx`, `McpSettings.tsx`, `packages/blue-app/src/shared/osc-control.ts` and `packages/blue-app/src/main/mcp-tools.ts`. The left rail selects OSC or MCP. Both show the preferred port above a status block. OSC lists supported messages while MCP groups credential actions below. Compared captures of the dark macOS renderer at 2× using advanced.blue with two adjacent phrases at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 1f4bd3d7a.

## Decisions

Native adapters live in blue-host. Ports and toggles are explicit per session. Bind only IPv4 loopback and start disabled. Restrict MCP to authenticated read-only summary requests. Limit request sizes and lifetime and do not log credentials or request content. GPUI tracks the active project and rejects stale replies on replacement. Preferences and dialogs never enter project history. Keep writes and LAN exposure out of this increment.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Original code in the existing license scopes. The blue-host local-control feature uses getrandom 0.3.4 and httparse 1.10.1 under MIT and subtle 2.6.1 under BSD-3-Clause. All three were already in the desktop dependency graph. Bundle their notices in local-control.txt. The portable inventory also gains the target-specific r-efi, wasip2 and wit-bindgen declarations. No Node dependency, helper expansion or external assets.
