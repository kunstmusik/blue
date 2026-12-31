# Proposal

## Why

Output currently clears its full-log selection on pointer down. Composers need to copy a diagnostic or part of a running log without including unrelated output.

## What Changes

- Add visible drag and double-click selection to Output and Project Messages.
- Keep Copy local to the selected text and preserve surviving text when the log advances.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Extend Output log commands and focus.

## Impact

Desktop panel rendering, log offset tracking and headless interaction tests. No project, execution, file or IPC changes.
