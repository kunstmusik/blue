## Why

A saved Subchannel can feed another Subchannel with a Send as well as its main output. A composer should be able to reopen that mix and perform with Clips.

## What Changes

Admit bounded manual Sends on Subchannel taps in the existing shared graph. Validate every edge including silent and disabled paths and preserve owner identity across changes.

## Capabilities

### Modified Capabilities

- `csd-generation` — Reopen eligible nested Subchannel Sends.

## Impact

Portable routing model and controlled host playback verification. No new runtime, system services or permissions.
