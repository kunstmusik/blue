## Why

The detached Track editor can commit code but cannot publish it to a playing pass. The live Orchestra plan requires an enabled arrangement assignment. The scheduled note collector in score/render/scheduled.rs requires one direct PianoRoll outside Tracks.

## What Changes

Admit one Track-owned GenericInstrument on a qualified scheduled pass. Apply a committed body explicitly from its detached window. Preserve the last confirmed sound on refusal.

## Capabilities

### Modified Capabilities

- `csd-generation` — Stable target for a scheduled Track body.
- `desktop-workbench` — Apply a detached Track body to Project Audio.
- `host-execution` — Confirmed Track body replacement.

## Impact

Phase 206 affects Track Apply to Audio. Keep existing project formats, permissions and dependencies. Keep multi-source and mixer-enabled replacement, BSB Track bodies and shared Clips passes separate.
