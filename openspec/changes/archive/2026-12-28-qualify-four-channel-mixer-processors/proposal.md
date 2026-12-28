## Why

Routing a four-output Score is useful only if compatible changes keep the two rear signals independent. Electron requires matching effect inputs and outputs. The original fixed stereo dispatch cannot establish that.

## What Changes

Extend the fixed routing companion for an initially empty four-channel ordinary Score. Qualify independent per-channel signal and constant gain expressions at Master Post. Check both declared widths and all emitted signals before publication.

## Capabilities

### Modified Capabilities

- `csd-generation` — Preserve matching widths across late processor installation.

## Impact

Existing Rust compiler and host path, model tests and controlled engine checks. Preserve stereo and the existing engine wire format. No changes to saved projects, devices or permissions.
