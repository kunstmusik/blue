## Why

A saved Send already occupies a slot at startup. The native live Mixer exposes automation targets only for later additions, so a running shared session cannot attach the same curve to a saved Send.

## What Changes

- Advertise a separate optional capability for routed startup Send automation.
- Publish the startup Send target before the first audible block and retain its identity through subsequent eligible revisions. Preserve the existing ownership handoff, retirement and failure behavior.
- Exercise the native publication in isolation before permitting a desktop session to rely on it.

## Capabilities

### Modified Capabilities

- `host-execution` — Automate a routed Send present at startup

## Impact

The native engine, its feature discovery tests and protocol notes change. Existing clients use their prior commands. No change to desktop admission, saved XML or the automation message format.
