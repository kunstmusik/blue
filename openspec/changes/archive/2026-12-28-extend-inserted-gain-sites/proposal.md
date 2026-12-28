## Why

An automated effect that can be pasted before the Source fader or after the Master fader should also be usable on the other compatible chains. Moving it across a Send changes which signal reaches the Subchannel.

## What Changes

- Allow the initial placement of the existing single eligible inserted Score gain on qualified Source, Subchannel and Master chains.
- Keep the placement bound to the confirmed processor. Do not use a curve update to relocate a sounding gain.
- Verify the order of the gain and Sends using real stereo capture and check undo and stale control authority.

## Capabilities

### Modified Capabilities

- `csd-generation` — Project one inserted gain on the selected Pre or Post chain of a qualified ordinary Score.

## Impact

Live Mixer model and integration tests. No new processing family, platform dependency or visible control.
