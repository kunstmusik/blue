## Why

The [Phase 267](../../roadmap.md#dynamic-mixer-gesture-parity) acceptance goal combines Score, Clips and managed input in one sounding project. Separate tests of control messages, instrument targeting and transport cannot establish that a held Track continues while the other owners join and leave.

## What Changes

- Require evidence for an ordinary shared launcher mix from two Clip Tracks through a Score join and selective return, measured control edits and independent managed input release.
- Compare explicit Project Audio power, parked edits and replay against a cold Clip launch and its Stop. Compare the final Score with an independent fresh Disk render.
- Keep the [gesture matrix](../../specs/desktop-workbench/live-mixer-gestures.md) explicit about remaining lifetime, routing and hardware qualification.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Verify shared Mixer controls and independent voice ownership across launcher transitions.

## Impact

This change adds opt-in desktop acceptance tests with controlled, silent engine output. It changes no commands, dependencies, permissions, saved data or shipping defaults. Managed test calls distinguish input ownership without claiming physical MIDI or end-to-end Piano Roll gesture coverage.
