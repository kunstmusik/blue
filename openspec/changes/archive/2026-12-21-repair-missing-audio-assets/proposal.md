## Why

Replacing individual Track files leaves repeated and nested paths unresolved.

## What Changes

- Offer an explicit review of missing project audio and apply confirmed replacements together through project history.
- Preserve unresolved paths, timing, ownership, undo, cancellation and stale-picker behavior. Check canonical save and reopen.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Batch repair of missing project audio.

## Impact

Separate host discovery from portable replacement and the editing session. Limit file access to authorized media and never rewrite arbitrary source strings.
