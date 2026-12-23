## Why

GPUI's OSC and MCP controls forget their port and offer MCP clients only two read tools. Electron remembers ports, chooses a free MCP port when the preferred one is taken, and lets clients read instruments, generated CSD and project resources.

## What Changes

- Add an OSC setting that is off by default. While it is on, OSC starts with the application and accepts messages from other computers.
- Add the same on and off setting for MCP. While it is on, MCP starts with the application, on this computer only.
- Remember the preferred OSC and MCP ports. Use the next free port when the MCP port is taken and show which one is in use.
- Add the read-only MCP tools `get_instrument` and `generate_csd`.
- Add Electron's read-only project resources.
- Copy a ready client configuration for the clients that Electron supports.

The project owner approved the OSC setting, its start with the application and access from other computers on 2026-12-23. On the same day the owner asked for the same setting for MCP: saved, and starting with the application while it is on. Project changes and playback control through MCP follow in `add-mcp-editing-and-playback`.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: MCP read tools, resources and port selection.
- `desktop-workbench`: Control settings and client configuration.

## Impact

- `rust/crates/blue-host/src/mcp*`, `apps/blue-gpui/src/{controls,settings/controls,workbench/control_summary}.rs` and tests
- No C++, XML or dependency change. OSC listens on every IPv4 interface when the user turns it on.
