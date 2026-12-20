## Why

Composers can open projects containing global UDOs but cannot reach their code or comments from the workbench. The new portable operation needs an editor that can distinguish overloaded definitions.

## What Changes

- Add an on-demand UDOs editor to the project Window menu and Cmd/Ctrl+3.
- Present signatures and let a user edit one existing project UDO's Code and Comments, including in a detached frame.
- Preserve the selection, pending text and history across tab switches, save, undo and redo.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` adds a project-scoped UDO workspace using existing docking and history.

## Impact

GPUI only. The Phase 75 document contract owns publication. Signature and list changes, conversion, preview, transfers, embedded UDOs and execution remain separate.
