## Why

Phase 379 addresses accidental loss of edits. Two real macOS sheets configured Discard as the initial responder. The native two-button Revert order cannot explicitly guard both Return and Space through GPUI.

## What Changes

Share semantic decisions for closing Settings, switching with pending project text, closing a Track instrument and saving before a transition. Offer Revert in Blue’s existing keyboard-safe prompt with Cancel selected.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Safe initial actions and explicit destructive decisions.

## Impact

Only these desktop decisions and their tests change. File ownership, history and persistence remain with the caller.
