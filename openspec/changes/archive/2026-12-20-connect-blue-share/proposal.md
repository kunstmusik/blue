## Why

GPUI needs a Tools → Blue Share workflow that keeps catalog operations separate from project content.

## What Changes

- Add category and latest browsing, detail preview with attribution and explicit library import.
- Prepare a local item for publication, sign in explicitly, confirm publication and manage owned submissions.
- Test failure, persistence, cancellation and unchanged project state with a controlled catalog.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Blue Share library workflow.

## Impact

Use the same SQLite repository and reusable Blue Share service as Electron. Keep session state and networking on a helper owned by the dialog service. Use isolated test data for all remote writes. Do not automatically retry uncertain publications or removals.
