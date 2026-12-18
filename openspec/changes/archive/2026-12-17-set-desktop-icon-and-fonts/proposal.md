## Why

Blue needs a recognizable desktop application and a stable font baseline before score editing and application zoom. Blue Synth Builder (BSB) uses authored sizes and styles that affect label bounds, so relying on whichever sans-serif face is installed obscures layout regressions.

## What Changes

- Install the original Java Blue Roboto faces in the GPUI process and use Roboto for proportional interface text. Keep the code and output font independent.
- Give the existing macOS app bundle Blue's icon and carry font attribution into the bundle.
- Establish native font checks before production BSB layout. Keep project font data independent of application typography.

## Capabilities

### Modified Capabilities

- `desktop-workbench` gains a bundled application icon and local fonts.

## Impact

Desktop assets, initialization, local macOS packaging and tests. No new project fields, portable dependencies, audio changes or release defaults. Initial review identified Blue's existing icon, Java Blue font assets under Apache-2.0 and a test-only reference to the existing GPUI Apple backend.
