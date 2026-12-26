## Why

Numeric sizes across GPUI have drifted from the approved font metrics. The Machine ruler uses 10 and several major titles use 16 or 18.

## What Changes

- Add the seven role definitions and scaled helpers under apps/blue-gpui/src/style.
- Migrate app text, correct the Machine ruler and major titles, preserve authored BSB sizing.
- Add ordinary desktop tests for metrics and source regression cases.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Desktop type roles.

## Impact

GPUI application-owned text and Rust checks. Keep the existing font assets and authored sizes.
