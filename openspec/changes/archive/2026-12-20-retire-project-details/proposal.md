## Why

Restore the Score width lost to duplicate controls and keep diagnostics accessible.

## What Changes

- Remove Project details and Syntax from the panel registry and migrate saved layouts.
- Route title editing through Project Properties, selection through Score and warnings through Output.
- Check read-only projects, standalone sources, focus, save, docking and zoom.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Project workspace without prototype panels.

## Impact

Preserve Generated CSD for read-only projects and make it available through Window when editing. Standalone Source is the document. Keep syntax status with engine output. Remove only retired identities when restoring valid layouts.
