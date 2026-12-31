## Why

On a shared Score, the desktop can forget its last valid meter sequence when a bad reading clears the display. The native subscriber already rejects delayed frames. The desktop pass should independently preserve this ordering. Existing playback and meter tests also leave the comparison between live edits, both Master lanes and the same performance's PCM implicit.

## What Changes

- Clear faulty readings and accumulated peaks while retaining each pass's last valid sequence.
- Verify rejection, correction, retirement and independent replay with deterministic observations.
- Compare shared Scheduled Score meter values against silent stereo capture through a live fader edit and undo.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-workbench` qualifies meter ordering and audio correspondence within one active pass.

## Impact

GPUI meter storage and desktop engine tests only. No XML, engine protocol, permissions, playback profile or control changes.
