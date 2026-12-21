## Why

Realtime playback currently forces the default output regardless of the user’s preferences.

## What Changes

- Discover available drivers and output devices explicitly and persist a validated selection for future qualified project playback.
- Cover stale and failed scans, unavailable selections, cancel, reset, conflicts and option dispatch. Preserve offline and managed capture output.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Realtime output selection.

## Impact

Retain separate desktop settings. Validate output IDs, avoid raw options, and use the existing Blue Engine discovery interface. Keep input enablement and physical routing qualification separate.
