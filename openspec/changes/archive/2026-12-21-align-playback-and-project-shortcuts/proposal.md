## Why

The native menus and keyboard routing miss frequently used Electron shortcuts.

## What Changes

- Route playback, loop and project close commands through the owning project and scope marker shortcuts to Score focus.
- Verify focus and modal behavior, dirty close, same-input desktop composition and playback, and matched visual references.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Playback and project commands across desktop frames.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
