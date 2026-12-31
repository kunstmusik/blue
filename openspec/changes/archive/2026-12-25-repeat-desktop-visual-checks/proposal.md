## Why

Temporary capture scripts can select a stale executable or lose evidence of which panel was active. A route count alone cannot prove layout or accessibility.

## What Changes

- Provide a reproducible capture command and guard against wrong output, duplicate or missing routes and dimensions.
- Check keyboard behavior, accessible names and geometry independently of image counts.
- Run the capture path, document inputs, negative checks, comparison and physical limitations.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Repeatable visual and accessibility regression checks.

## Impact

Opt-in desktop verification and ordinary headless regression tests. No release configuration change.
