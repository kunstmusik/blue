## Why

Moving a qualified gain between Mixer taps must preserve the control a composer is performing. A second copy, a new parameter or a different processor cannot silently inherit that control.

## What Changes

- Carry the single admitted stereo gain and its control identity across ordered Send, Pre and Post positions.
- Check manual control, automation handoff where eligible, refusal and restoration in the same running Score.

## Capabilities

### Modified Capabilities

- `csd-generation` — Bind a movable gain to its original control.

## Impact

Portable route projection, the host routing adapter, Score admission and tests. No new device, CSD scripting, file format or execution authority.
