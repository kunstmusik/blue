## Why

A composer can add a delay after a saved gain on a Subchannel, bypass the gain and remove the entire strip. The current ordinary Score projection requires the full processor image to survive removal unchanged. It also rejects the implicit unity gain in Electron’s example before removal.

## What Changes

Qualify the two independent literal delay taps on ordinary Score. Validate removal and restoration by comparing the ordered processor image with just the affected strip omitted. Preserve the exact removed entries for Undo, including bypass and authored site order.

## Capabilities

### Modified Capabilities

- `csd-generation` — Validate whole-strip changes against the acknowledged Score processor image.

## Impact

Extend portable Mixer projection after the Phase 304 and 304a edge work. Keep runtime admission at the host boundary for the subsequent publication change. Preserve typed history, XML, stock compilation, shared playback admission and existing wire formats.
