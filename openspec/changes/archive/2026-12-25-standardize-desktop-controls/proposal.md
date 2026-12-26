## Why

Kit component defaults override the enclosing typography and leave inconsistent keyboard focus, button states and tab selection.

## What Changes

- Map palette and active-tab states in style.rs. Align inputs and labels in control owners with role tests.
- Bound dock popups, improve keyboard splitter focus and check pressed metadata.
- Check constrained zoom, rendering and actions without replacing Kit focus or dispatch.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Shared desktop control styling.

## Impact

GPUI theme, field and label treatment, internal splitters, tabs and workbench menu bounds. Docking and menu dispatch remain owned by Kit.
