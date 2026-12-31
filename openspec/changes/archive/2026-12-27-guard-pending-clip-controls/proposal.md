## Why

The audio thread may restart a Clip between a panel gesture and command consumption. Checking only the Track, instance and run lets an old Stop silence the restarted voice.

## What Changes

Wait for the preceding command to be consumed, compare affected Tracks at host submission and verify any still-pending reservation on the audio thread. Preserve existing unguarded encodings and ticket-scoped cancellation.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Protect launch and scoped controls while prior requests await consumption.
- `host-execution` — Check pending ownership at the native boundary.

## Impact

Phase 258b2 changes launcher dispatch, blue-host and an optional Blue Engine protocol feature. Existing clients and ordinary requests keep their encodings. No change to project files, authorization, layout or playback ownership.
