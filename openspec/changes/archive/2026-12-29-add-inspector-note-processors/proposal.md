## Why

Composers inspecting a Score placement have to leave Properties to see or edit its processor chain. An Instance can have its own chain even when it has no general property binding.

## What Changes

- Show eligible placement chains below Repeat Point, including empty and chain-only states.
- Provide compact order, add and remove buttons, a keyboard-accessible context menu and the existing parameter editors.
- Commit accepted inline changes individually while retaining staged dialogs.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-workbench` — Extend Score note processor chains with placement editing in Properties.

## Impact

The GPUI inspector and Score chain views share the existing typed history path. No XML, execution, dependency or public API changes.
