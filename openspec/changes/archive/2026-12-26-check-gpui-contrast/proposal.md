## Why

The Electron CSS audit cannot detect failures in the palette and theme that GPUI actually uses. The Piano Roll degree text and shared control edge illustrate the gap.

## What Changes

- Measure representative desktop text, indicators and interactive states using the applied Kit theme and Blue palette in ordinary tests and CI.
- Correct measured contrast failures in application chrome. Preserve authored colors.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` adds a regression contract for composited desktop contrast.

## Impact

Desktop style and desktop CI only. No project, engine, package or dependency changes.
