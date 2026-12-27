## Why

A source feeding two independent returns before the fader currently loses negotiated live routing. The native route already describes ordered Send tokens at each tap.

## What Changes

- Qualify a second unautomated fixed Send on each eligible source Pre chain. Keep Post and return rules, capacity, fallback and activation unchanged.
- Exercise independent levels, preview cancellation, bypass, retargeting, rejection, recovery and history while a note sounds.

## Capabilities

### New Capabilities

### Modified Capabilities

- `csd-generation` admits two distinct source Pre writers in the same negotiated graph.
- `host-execution` retains independent ownership and playback across changes to either Send.

## Impact

Live Mixer qualification and checks in blue-data, managed engine and desktop tests. No new wire fields, XML, user controls or permission changes.
