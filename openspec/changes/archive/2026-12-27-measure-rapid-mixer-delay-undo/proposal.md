## Why

The settled shared delay capture waits much longer than the retirement fade. Pending queue tests do not show what the native processor produces during that interval.

## What Changes

Use a real, silent Csound performance driven in 64-frame blocks at 48 kHz. Remove a saved stereo delay and restore a fresh instance 64 to 448 frames later. Repeat from a restored instance. Compare independent PCM predictions for both lanes, including the first echoes at 624 and 912 frames.

## Capabilities

### Modified Capabilities

- `host-execution` — Retirement and rapid restoration of a stateful Mixer processor

## Impact

Cover a cancelled removal and a restoration after expiry. Verify distinct processor ownership, applied revision and actual frame at every transition, including held source continuity and no duplicate processing. Keep block-controlled audio and desktop interaction evidence separate.
