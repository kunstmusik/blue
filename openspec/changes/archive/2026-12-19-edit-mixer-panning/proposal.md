# Phase 59 — Mixer panning

## Why

A project can already store pan parameters, modes and law, but the mixer offers no way to inspect and edit them.

## What Changes

- Expose project panning settings and the Balance, Stereo Pan and Dual Pan controls on applicable strips.
- Keep inactive positions and automation, distinguish confirmed mono tracks from stereo buses and verify the audible result.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers validated panner and project law edits.
- `desktop-workbench` covers Mixer Settings, pan controls and explicit audio-root selection.
- `host-execution` covers scoped Track audio metadata and playback requests.
- `csd-generation` covers consistent mono and stereo panning from resolved media layout.

## Impact

Builds on Phases 57–58. Includes a required simple Track clip routing and host access step before the mono panner, the existing metadata boundary, native and WASM generation and offline audio verification. Defer live channel updates. Use original work in the existing license scopes. No new dependencies or assets are planned.
