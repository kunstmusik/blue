## Why

The transport does not expose native shared pause or resume.

## What Changes

- Expose Pause and Resume in the primary transport for the supported shared owner.
- Test confirmed state, pending clicks, session ownership, release and resumption against the engine and Electron.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Visible pause and resume.

## Impact

Use existing sequenced shared control and observed native run ownership. No automatic selection of unrelated graphs, new protocol, script execution or external services. Stop on teardown and reject invalid or stale ownership. Keep unsupported profiles explicit.
