## Why

A source fader with simultaneous Pre and Post Sends should change only the direct signal and the Post contribution. A return can run in a different order from its location in the Mixer. Existing isolated control checks do not prove which signal a panner or meter follows in that case.

## What Changes

- Exercise preview cancellation, commit, competing mute, Undo, Redo, Master gain and output reassignment in a routed stereo Score with two Sends.
- Independently measure the same return on ordinary playback with panning enabled. Verify mode, law, boost, mute and gain with meter readings attributed by strip identity.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Require control and meter attribution across a two-tap stereo mix.

## Impact

This [Phase 266](../../roadmap.md#dynamic-mixer-gesture-parity) verification change extends desktop regression coverage. It preserves the existing manual writer and routing admission rules and adds no production controls, permissions or UI changes.
