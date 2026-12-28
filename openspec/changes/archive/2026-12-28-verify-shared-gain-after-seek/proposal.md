## Why

Moving the participating Score while a Clip is held changes the position of project automation. The Clip must keep its own phase through the discontinuity.

## What Changes

Check a forward and a backward seek against the measured signal and the actual crossings while an inserted gain is present.

## Capabilities

### Modified Capabilities

- `host-execution` — Apply the new project beat to the inserted gain on the seek block.

## Impact

Opt-in host verification and any necessary correction to the shared clock path. Existing device and controller boundaries are unchanged.
