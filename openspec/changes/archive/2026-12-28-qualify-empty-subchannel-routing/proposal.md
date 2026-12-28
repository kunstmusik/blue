## Why

A project with one unused Subchannel can start in a fixed playback profile even though the ordered Mixer supports its complete graph. This prevents a supported filter paste from reaching the running Mixer.

## What Changes

Try ordered playback on an empty, direct stereo layout that contains an unused Subchannel. Retain existing qualification and fallback.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Preserve eligibility for a live insert when an unused Subchannel is present.

## Impact

Desktop startup selection and tests. No engine or file format change.
