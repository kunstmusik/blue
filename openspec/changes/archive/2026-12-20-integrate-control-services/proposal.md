## Why

Composers need local transport control and read-only inspection of the selected project from compatible clients.

## What Changes

- Add opt-in OSC and MCP sections to Settings with explicit start and stop, preferred port, effective status and diagnostics.
- Route Electron OSC Score and Blue Live addresses through committed workbench commands.
- Provide an authenticated loopback MCP endpoint with session-only credentials and a read-only project summary. Never evaluate project code, write files or edit documents on an inspection request.
- Verify invalid input, unavailable projects, transport behavior, shutdown and restart in isolation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Local control services.

## Impact

Native adapters live in blue-host. Ports and toggles are explicit per session. Bind only IPv4 loopback and start disabled. Restrict MCP to authenticated read-only summary requests. Limit request sizes and lifetime and do not log credentials or request content. GPUI tracks the active project and rejects stale replies on replacement. Preferences and dialogs never enter project history. Keep writes and LAN exposure out of this increment.
