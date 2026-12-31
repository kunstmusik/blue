## Why

Without a visible close action it is difficult to dismiss a panel. The owner prefers balanced tab padding with a close mark on rollover.

## What Changes

- Expose a close affordance on hover for eligible tabs without shifting adjacent controls.
- Check hover exit, stable geometry, cancellation and correct scope.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Close dock tabs on hover.

## Impact

Native desktop tab presentation and project-scoped close dispatch.
