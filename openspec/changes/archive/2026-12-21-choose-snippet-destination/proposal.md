## Why

Selection capture currently creates a root entry in the full repository tree. Electron lets the author choose the group and review the text first.

## What Changes

- Open a dedicated editable name, group and code form for a selection, and save one snippet through the existing revision-checked profile.
- Preserve drafts through conflicts, input composition and cancellation, block native and detached teardown while a form is active, and test group replacement.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Select the destination for captured code.

## Impact

Use the existing native modal and repository worker. Keep explicit confirmation on discard. Keep project history and insertion independent.
