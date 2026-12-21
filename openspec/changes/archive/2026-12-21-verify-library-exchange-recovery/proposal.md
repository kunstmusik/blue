## Why

Shared library changes can be lost if clients disagree on payload identity or allow recovery in the presence of an active peer.

## What Changes

- Preserve the shared Electron SQLite contract across supported resource edits and XML exchange and refuse recovery during active use.
- Compare exported artifacts through Electron and the GPUI repository helper on disposable profiles. Test a concurrent write, a stale edit, active recovery refusal and subsequent reopening.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Shared library exchange and recovery checks.

## Impact

Use only disposable data and the existing live reference test harness. Existing storage, migrations, locks and helper operations remain unchanged.
