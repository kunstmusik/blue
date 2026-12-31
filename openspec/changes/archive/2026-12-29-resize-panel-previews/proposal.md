# Proposal

## Why

Dragging Mixer’s top edge when it previews over a populated bottom dock can resize or hide the tabs underneath. Composers need to inspect a larger panel while preserving their workspace.

## What Changes

- Give a preview its own live resize gesture and cancel stale drags.
- Remember a panel’s height on the bottom and widths on each side independently across docking and restart.
- Keep earlier layouts readable and transient previews closed at startup.

## Capabilities

### Modified Capabilities

- `desktop-workbench` extends temporary preview of a collapsed auxiliary tab.

## Impact

Only the Rust desktop’s rail presentation, input and layout preferences change. Project XML, history, engine behavior and dependencies stay unchanged.
