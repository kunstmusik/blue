# Arrange and reuse BlueSynthBuilder controls

## Why

An instrument designer needs to work with related controls as a unit, reuse them without identity collisions and change their typography.

## What Changes

- Add reversible group, break group and copy/paste operations with typed inputs, nested identities, XML and history checks.
- Connect marquee, multi-selection, clipboard and alignment commands on the active canvas. Match the Electron placement and distribution rules.
- Add the GPUI font chooser for labels, groups and knobs with explicit confirmation. Cover stale dialogs, cancellation and geometry refresh.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds BlueSynthBuilder groups and detached copies.
- `desktop-workbench` adds BlueSynthBuilder design selection tools.

## Impact

Portable builder editing, JS wire types, native and WASM checks and the Orchestra designer.
