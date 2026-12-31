## Why

An OS error alone does not tell a composer which project disappeared or how to preserve their edits safely.

## What Changes

- Identify the failed target and safe next action.
- Verify failed Save keeps path, dirty state and edits. Recover via Save As without modifying another window’s file.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Recover from missing or externally modified save targets.

## Impact

Desktop save failure messages, history and Save As recovery tests.
