## Why

The host can automate new Mixer ports, but the Score projection only recognizes a single Send. A composer should be able to draw a level or Balance curve while listening.

## What Changes

- Qualify new Subchannel levels and Balance alongside independently authored Sends.
- Retain each domain, clock, manual fallback and stable identity across edit and history.

## Capabilities

### Modified Capabilities

- `csd-generation` — Project automation for new Subchannels on the Score clock

## Impact

A level and Balance share a physical slot. Each must keep its own identity and legal range. Preserve project XML, startup CSD, typed history and existing runtime grants.
