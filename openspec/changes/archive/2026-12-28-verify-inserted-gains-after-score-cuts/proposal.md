## Why

A composer can start playback inside a phrase and paste an automated effect after the transport has advanced again. The audible gain must follow the original composition at that moment. A projected list of points alone cannot demonstrate which clock the running engine uses.

## What Changes

- Prove a held stereo source through live insertion after a nonzero ordinary Score start.
- Check the transition against the authored line across an interior knot and subsequent control ownership changes.
- Verify that stale projections cannot move a writer onto another pass.

## Capabilities

### Modified Capabilities

- `host-execution` — Verify ordinary Score time across a live gain insertion after a nonzero start.

## Impact

Rust host and model tests, with the real engine opt-in only. No new execution access, engine feature or project format.
