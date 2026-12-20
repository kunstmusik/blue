## Why

A keyboard needs per-press identity, project tuning and a qualified powered engine before live cell triggering.

## What Changes

- Prepare a managed engine, validate voice submissions, reconcile performed receipts and release by owner.
- Provide MIDI mapping and a dockable virtual keyboard. Surface unavailable targets and device qualifications.
- Check overlapping pitches, panic, disabled state, cancellation, stale presses and audio.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Managed virtual MIDI input.
- `project-editing` — MIDI mapping, scale and note conversion.
- `host-execution` — Project Audio note ownership and receipts.

## Impact

Use the existing Player and a negotiated project-input-v1 performance. Never send raw score text. Bind a press to one project revision and run. End voices on release, lost focus or retirement, including queued requests. Qualify physical devices independently from on-screen input.
