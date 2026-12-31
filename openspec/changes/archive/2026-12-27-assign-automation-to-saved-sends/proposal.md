## Why

A composer who starts with a saved manual Send should be able to attach and edit a curve just as on a newly added Send. The compiler and host currently decline all startup tokens.

## What Changes

- Admit an automation assignment made after shared playback confirms a previously manual routed Send.
- Require verified engine support, current site and control identity. Preserve the installed sound and indicate a deferred edit when the engine cannot honor the new curve.
- Check manual recovery, Undo, Redo, independent copies and unsupported cases. Keep existing automation at initial project launch separate.

## Capabilities

### Modified Capabilities

- `host-execution` — Assign a curve to a saved manual Send during shared playback

## Impact

Includes the portable routing projection, host capability and publication checks and desktop reconciliation on the existing Mixer controls. No change to XML, the desktop design, ordinary Score automation or legacy protocol commands.
