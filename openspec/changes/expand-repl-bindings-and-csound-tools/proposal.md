## Why

Electron's JavaScript, Python and Clojure consoles can inspect the open project through `blueData`, `blueProject` and `blueProjectDir`. GPUI gives JavaScript nothing and Java only the project directory. The Csound editor also lacks Open Manual for the opcode at the caret and the insertion menus for Blue variables and opcodes.

## What Changes

- Add the read-only project bindings to all three consoles, with Electron's names and fields.
- Add Open Manual for the opcode at the caret.
- Add Blue variables, opcodes and Blue opcodes to the code context menu.

Clojure project dependencies are not part of this change, because they download code.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: Data available to console sessions.
- `desktop-workbench`: Editor menu entries.

## Impact

- `rust/crates/blue-host/src/{javascript,java}/console.rs`, `apps/blue-gpui/src/{workbench/console,workbench/editor,csound,about}` and tests
- No C++, XML or dependency change and no new permission.
