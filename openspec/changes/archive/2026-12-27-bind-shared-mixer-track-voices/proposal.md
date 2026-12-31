## Why

Electron exercises Track and Orchestra Sends in its dynamic Mixer workflow. Rust currently declines the shared routing companion whenever a Track adds a writer. Treating a generated instrument number as proof of ownership would allow a replacement instrument to inherit the old voice.

## What Changes

- Qualify a single directly routed, enabled stereo Track instrument, alone or beside one independently bound numeric Orchestra instrument. Accept a proven association to the originating Track. Preserve native grouped strips, including empty display names. Check flat linked legacy sources separately.
- Carry the stable Track identity, replacement mark, generated assignment, channel identity and source order through shared startup and later proposals, including history. Reject stale or conflicting ownership, private voices and ambiguous name fallbacks.
- Verify supported fader, gate and Send changes on held voices under real silent playback, including cancellation or Undo. Keep ordinary rendering and unsupported fallbacks available.

## Capabilities

### Modified Capabilities

- `csd-generation` — Bind a Track instrument to its shared Mixer strip

## Impact

Track identity cannot be recovered from its name or generated number alone. An older worker or reassigned strip must not change the current voice. Keep grouped, legacy and unsupported cases distinct. Preserve project XML, startup CSD, typed history and existing runtime grants.
