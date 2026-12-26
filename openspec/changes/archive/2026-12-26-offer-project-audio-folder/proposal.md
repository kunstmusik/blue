# Offer audio access when opening a project

## Why

Opening a project from the desktop supplies no audio folder. A composer with moved recordings cannot reach automatic discovery or use the existing repair command without relaunching from the terminal.

## What Changes

Offer an optional folder choice after recovery and cleanup for saved editable projects that reference repairable audio. Allow a later retry from Missing Audio Assets. Use the existing local audio grant and reversible repair workflow.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` gains interactive audio folder authorization for project discovery.

## Impact

GPUI workbench opening, project media state, recovery completion and the native folder picker. No model, XML, CLI or execution-permission changes.
