## Why

A composer should be able to adjust an automated Send while a Clip sustains and Score transport joins or stops.

## What Changes

- Use the confirmed Project Audio routing receipt to deliver eligible shared curves.
- Preserve unrelated voices, Score transport ownership, history and manual release.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Hear shared Mixer automation during Clip playback

## Impact

Clip refresh and startup may support different projects from the running session. Do not restart the shared run to simulate a continuous edit. Preserve project XML, startup CSD, typed history and existing runtime grants.
