## Why

The live Mixer can already hand an installed parameter from the composer to an automation curve. A one-point hold uses two engine acknowledgments. If only the first succeeds the next loop can start with an unconfirmed value. On routed playback a successful assignment can also be described as waiting for Play.

## What Changes

- Confirm the hold separately from removing its predecessor. Preserve the pass and block conflicting writes and unsafe repeat while its level is unknown.
- Distinguish replacing a rack from handing over its existing control. Exercise stale previews, assignment, Undo, refusal and recovery.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Reconcile live automation ownership against confirmed outcomes.

## Impact

Phase 264b affects desktop live delivery and the portable description of pending changes. No new protocol, storage or execution authority.
