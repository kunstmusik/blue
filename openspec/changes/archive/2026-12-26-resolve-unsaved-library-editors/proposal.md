## Why

A library draft blocks closing a project but the current guard only reveals one editor. Composers need one decision that includes hidden edits before closing or replacing that owner.

## What Changes

- Count active and parked dirty library editors and offer Save All, Discard or Cancel.
- Resolve the decision before project close, Quit or Revert. Stop on stale answers or unresolved writes.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Resolve unsaved library drafts separately from the project decision.

## Impact

GPUI project owners and library editors reuse existing native storage and project history. No format or dependency changes.
