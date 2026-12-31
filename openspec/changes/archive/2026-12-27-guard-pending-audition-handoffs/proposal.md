## Why

A parked engine observation can predate a requested Score or Clips launch. The worker also cannot see a Blue Live trigger that is still preparing. A selection audition can consequently try to take Project Audio from a composer who has just requested playback.

## What Changes

- Check current Blue Live work and pending transport requests before offering or accepting a separate audition and before starting a new shared audition.
- Keep new Blue Live triggers and repeat preparation out of an outstanding separate audition handoff. Resume admission and clear the wait notice after a refusal. Stop revokes a reserved release even when the previous observation is parked.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Coordinate pending playback requests with selection audition.

## Impact

Only GPUI admission and deterministic tests change. Retain the same worker, voices, project data, playback protocol and grant boundaries.
