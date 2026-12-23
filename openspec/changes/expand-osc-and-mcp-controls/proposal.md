## Why

GPUI's OSC and MCP controls forget their port and offer MCP clients only two read tools. Electron remembers ports, chooses a free MCP port when the preferred one is taken, and lets clients read instruments, generated CSD and project resources.

## What Changes

- Remember the preferred OSC and MCP ports. Use the next free port when the MCP port is taken and show which one is in use.
- Add the read-only MCP tools `get_instrument` and `generate_csd`.
- Add Electron's read-only project resources.
- Copy a ready client configuration for the clients that Electron supports.

Starting either server stays a manual action for one project, on this computer only. Automatic start, saved credentials, access from other computers, project changes and playback control through MCP need the owner's decision and are not part of this change.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: MCP read tools, resources and port selection.
- `desktop-workbench`: Control settings and client configuration.

## Impact

- `rust/crates/blue-host/src/mcp*`, `apps/blue-gpui/src/{controls,settings/controls,workbench/control_summary}.rs` and tests
- No C++, XML or dependency change and no new permission.
