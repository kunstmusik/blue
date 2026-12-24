## Why

Electron lets MCP clients edit a project and control playback. GPUI's MCP server can only read. The project owner approved editing and playback on 2026-12-23, off by default and allowed by permission.

## What Changes

- Add Electron's tools `update_instrument_code`, `upsert_instrument`, `update_score_object`, `set_project_properties`, `transport_play`, `transport_stop` and `render_to_disk`.
- Ask in Blue the first time a client wants to edit the project, control playback or write a rendered file.
- Show what is allowed in the MCP settings and let the user withdraw it at any time.

The owner approved disk rendering through MCP on 2026-12-23.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: MCP tools that edit and control playback.
- `desktop-workbench`: Permission prompt and its settings.
- `project-editing`: Edits by an MCP client never stop playback.

## Impact

- `rust/crates/blue-host/src/mcp*`, `apps/blue-gpui/src/{controls,settings/controls}.rs`, the workbench prompts and tests
- No C++, XML or dependency change. A new permission that the user gives in Blue.
