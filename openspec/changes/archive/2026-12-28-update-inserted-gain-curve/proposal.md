## Why

A confirmed automated gain inserted during ordinary Score playback already has a private channel. Editing the curve must update that writer without losing the sound, giving a stale caller access to another processor or reallocating a processor.

## What Changes

- Validate a curve-only replacement for the acknowledged owner and current playback pass.
- Update its private definition on the serial host path. Publish the new curve only after acknowledgement.
- Cover rejection, uncertain delivery, replay and measured stereo output separately from desktop interaction.

## Capabilities

### Modified Capabilities

- `host-execution` — Replace the curve for an existing inserted Score gain.

## Impact

Rust projection, host and tests. No change to saved projects, engine protocol or public manual control access.
