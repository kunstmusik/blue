## Why

The Master Post rack recognizes direct gain expressions. Putting the same calculation in a local UDO prevents live editing and the editor currently classifies a UDO body edit as a change for the next Play. Phase 264a closes this gap for a simple stereo gain while keeping unsupported code outside the running pass.

## What Changes

- Recognize a self-contained classic gain UDO called once on each input of a single Master Post effect.
- Submit confirmed body changes through the existing live Mixer path. Test Cancel, OK, Undo, Redo, refusal and the next successful edit with a held voice.

## Capabilities

### Modified Capabilities

- `csd-generation` — Qualify isolated gain UDOs using typed stereo lanes.
- `desktop-workbench` — Route confirmed private gain body changes through Mixer reconciliation.

## Impact

Portable Mixer qualification, live edit classification, and editor and host tests. No new parser for general Csound, XML, runtime permissions, UI controls, engine protocol or new application dependencies.
