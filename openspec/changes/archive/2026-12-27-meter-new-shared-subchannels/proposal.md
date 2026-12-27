## Why

A Subchannel added to powered playback needs actual meter samples as well as an audible route. The shared meter stream already carries these lanes, but the existing reader maps only the original strips.

## What Changes

- Use the confirmed strip identity and lifetime to read the additional samples.
- Keep the original shared meter layout and a single subscription.
- Reset peaks on removal, replacement and shutdown.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Shared Subchannel meter display
- `host-execution` — Shared meter frames

## Impact

Host and desktop shared meter observation and tests. No change to native publication, XML or realtime Csound signal paths.
