## Why

Stereo Scores with panning currently lose dynamic Mixer routing even when their original strip panners have been compiled. Existing Balance, Stereo and Dual Pan writers should remain valid while the composer builds a Subchannel.

## What Changes

- Qualify the dynamic companion on a supported Score beginning with manual panners on the compiled strips.
- Preserve compiled mode, width, position, pan law and boost writers, native tap order and fixed fallback. Keep additional new Subchannel modes explicit.

## Capabilities

### Modified Capabilities

- `csd-generation` — Preserve compiled stereo pan processing in a dynamic companion.
- `host-execution` — Authorize the compiled Score pan writer only in the qualified routed mode.
- `desktop-workbench` — Retain active Score panner updates on a qualified routed pass.

## Impact

Portable Csound rendering and live projections, managed host controls and GPUI admission. No file format, plugin, network or grant changes.
