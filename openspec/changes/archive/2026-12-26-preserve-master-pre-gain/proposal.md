## Why

One manual gain in Master Pre currently prevents a composer from changing a qualified Master Post rack while the Score plays, even though the ordinary playback plan already owns the gain and its bypass switch.

## What Changes

- Allow a single enabled manual stereo Master Pre gain to retain its stock writer and gate alongside a fixed live Post rack.
- Keep the dynamic routing companion unavailable for this combination. Guard the compiled Pre owner against duplicate processing and verify rejected control and bypass delivery.

## Capabilities

### New Capabilities

### Modified Capabilities

- `csd-generation` qualifies the preserved Master Pre span.
- `host-execution` keeps its writer and gate independent of Post admission.

## Impact

Ordinary managed Score playback, control delivery and tests. No visual, XML, stock render, protocol, packaging or permission change.
