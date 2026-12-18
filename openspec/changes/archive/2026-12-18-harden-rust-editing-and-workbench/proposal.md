# Harden Rust editing and workbench conventions

## Why

Public editing commands expose undo internals, callers compare English errors, and recent-file publication can stall the desktop. Repeated drawing and file helpers are already drifting. Address the reviewed paths before adding more editors.

## What Changes

- Separate public commands and private undo records. Give native callers typed edit failures and keep JS diagnostics compatible.
- Preserve saved data and immediate recent-list behavior while moving recent publication off the UI thread.
- Centralize desktop style and persistence conventions. Make focus, redraw and lifecycle owners explicit. Use ordinary Rust module layouts.
- Record concrete contributor rules and regression checks.

## Capabilities

### Modified Capabilities

- `project-editing` gains a typed native failure contract and private restore operations.
- `desktop-workbench` gains background recent-file publication and explicit render ownership.
- `rust-development` gains review conventions for future Rust changes.

## Impact

Native Rust command users need to handle typed failures. Text edits and patches reject previously accepted positional arrays outside the named-field contract. XML, documented JSON shapes, compiler results, dependencies, permissions, visible styling and release defaults stay unchanged.
