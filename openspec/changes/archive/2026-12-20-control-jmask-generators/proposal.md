## Why

The current editor lacks the remaining JMask parameter families.

## What Changes

- Expose generator-specific settings, applicable modifiers and tables from the parameter row.
- Preserve detached draft, Test, Apply, undo and cancellation behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — JMask generator and modifier controls.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
