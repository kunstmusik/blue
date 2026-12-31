## Why

A mono Track and a stereo processor require different pan laws. The ordinary live routing companion currently refuses all cold insertion when panning is enabled.

## What Changes

Use a compiler-proven mono Track layout and the engine's adopted stereo status to switch the generated panner during one independently qualified stereo gain insertion and retirement.

## Capabilities

### Modified Capabilities

- `csd-generation` — Follow the adopted processor layout in the ordinary mono Track panner.

## Impact

Ordinary Score live routing generation and controlled host tests. No scheduling or launch policy changes.
