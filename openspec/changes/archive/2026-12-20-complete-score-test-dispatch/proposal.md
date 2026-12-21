## Why

Some score families with an Electron Test action still have no reachable command or shortcut in the Rust editor.

## What Changes

- Expose the applicable editor Test controls and route the selected draft through isolated note generation or an explicit runtime diagnostic.
- Preserve the Tracker Tie binding, local timing, private voice allocation, and cancellation on a target change. Do not execute external commands.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Family specific score previews.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
