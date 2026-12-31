## Why

A composer should be able to copy a Send whose level follows a curve and adjust the new Send independently. A correct XML copy alone cannot show which amounts are sounding.

## What Changes

- Exercise duplication after the original Send and its curve are confirmed in a shared session.
- Verify a new manual control starts at the stored amount, its edits and history affect only that copy and the original follows its curve. Compare the sound during sustained playback.
- Keep startup from a saved automated project as a distinct engine change.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Duplicate a Send during shared automation

## Impact

The affected behavior is the existing Mixer command, project history and shared engine handoff. There is no change to file formats, menus, installed resources or release defaults.
