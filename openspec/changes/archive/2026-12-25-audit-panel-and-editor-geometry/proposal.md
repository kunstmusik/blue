## Why

Shared controls do not guarantee usable panel composition or intact authored geometry. An empty editor and a populated one can also expose different layout problems.

## What Changes

- Compare Welcome and every panel route with Electron at both sizes and record follow-ups.
- Correct observed presentation defects and check constrained behavior.
- Exercise authored BSB sizing, group containment and hit geometry across zoom levels.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Panel and authored editor visual checks.

## Impact

Desktop panel presentation, authored BSB bounds and their tests. Record remaining discrepancies by panel and state.
