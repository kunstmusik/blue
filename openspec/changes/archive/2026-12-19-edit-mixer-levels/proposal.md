# Phase 58 — Mixer faders

## Why

The displayed level and tapered cap in GPUI currently provide no way to adjust gain. Composers need exact edits that sound the same after reopening.

## What Changes

- Edit all strip levels by relative drag, keyboard, unity reset and numeric entry using Electron’s taper.
- Keep previews local, commit once and verify the next rendered signal.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers validated, reversible strip gain edits.
- `desktop-workbench` covers tapered fader gestures and precise entry.

## Impact

Builds on Phase 57. Reuse existing dB storage and CSD rendering. Keep automation data intact and defer live fader streaming. Use original work in the existing license scopes. No new dependencies or assets are planned.
