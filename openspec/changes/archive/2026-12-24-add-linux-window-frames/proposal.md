## Why

On Linux, Blue's windows have no title bar, so the user cannot see a title, maximize a window or drag it. The resize cursor appears at the window's sides, but dragging does not resize. A floated panel also repeats the menu bar of the main window. The project owner reported both on 2026-12-23.

## What Changes

- Draw a title bar with the title and window buttons where the Linux desktop draws none.
- Make the window edges resize the window there.
- Remove the menu bar from floated panels on Linux and Windows.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Window frames on Linux and the content of floated panels.

## Impact

- `apps/blue-gpui/src/{main,menus,welcome,settings,about}.rs`, `apps/blue-gpui/src/workbench/{frames,frame_actions,effects}.rs` and tests
- No C++, XML or dependency change.
