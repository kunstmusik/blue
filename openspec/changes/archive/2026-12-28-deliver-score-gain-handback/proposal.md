## Why

Removing a Score automation line should return an already installed gain to its authored amount. Undo should restore the moving curve on the same voice. The queue must distinguish the confirmed audio state from the latest project state when the composer acts quickly.

## What Changes

- Reuse the ordered private control path for Remove Automation, Undo and Redo on the confirmed ordinary Score gain.
- Reconcile queued and in-flight commands against actual acknowledgements, including refusal. Preserve unrelated changes and manual preview fencing.
- Verify typed desktop history and held stereo samples with the release engine.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Deliver live assignment removal and restoration on the same confirmed Score gain.

## Impact

Desktop queue and tests. No new panel, serialized format, external authority or engine command.
