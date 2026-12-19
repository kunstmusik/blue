# Move, minimize and maximize panel groups

## Why

Users need room for the score and editors, including when the destination edge is empty. Moving a tab or opening a rail must not manufacture a replacement session.

## What Changes

- Movement owner — Implement edge targets, tab and group moves, stale drag checks and tests in `workbench/movement.rs`.
- Rail owner — Render scalable edge rails and slideout controls in `workbench/rail.rs` and exercise pointer interaction.
- Workbench owner — Wire slideout lifetimes, sizes, menus, focus and group zoom in `workbench.rs` and scoped modules. Test pinned, minimized, hidden, zoomed and constrained states.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Move, minimize and maximize panel groups.

## Impact

Desktop UI only. Existing XML, engine and project history contracts remain in force.
