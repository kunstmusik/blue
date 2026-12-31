## Why

Users need a safe path to import, export and recover repository content.

## What Changes

- Support explicit XML import and export of saved code with revision checks and recoverable conflict diagnostics.
- Verify cancellation, preserving existing data on failure, conflict recovery, protected paths and legacy retry.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Code repository XML exchange and recovery.

## Impact

Use a native picker, typed bounded codec and staged no-clobber export. Preserve drafts during retry and require confirmation to discard changes. Refuse destructive reset of corrupt, unsupported or active stores.
