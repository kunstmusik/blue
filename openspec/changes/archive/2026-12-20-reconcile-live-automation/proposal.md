# Phase 73 — Reconcile live automation

## Why

While listening, composers need completed Score automation edits and their undo and redo to change the intended sounding parameter. A failure or incompatible change must leave the project edit available and explain when explicit replay is required.

## What Changes

- Reconcile supported committed automation-only edits against the active ordinary engine performance, initially with compatible existing definitions and bounded atomic updates.
- Keep the same playback clock through successful updates. Bind writes and acknowledgments to the sounding run and the exact compiled parameter.
- Keep manual control ownership coherent with the audible automation. Block competing writes and require controlled retirement and replay when an update remains ambiguous. Defer transitions that cannot be published safely through the negotiated protocol.
- Apply the latest project on explicit Play. Scheduler, shared playback and hot graph changes follow in separate work.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Keep committed automation and a compatible sounding performance reconciled. Report deferred or failed publication without discarding authored changes.
- `project-editing` — Admit verified automation updates and keep committed edits saveable if runtime delivery must wait for replay.

## Impact

Phase 73 depends on the typed Score automation operations and editor phases, `play-projects-on-engine-server` and `control-live-project-parameters`. It affects GPUI change routing, Player, engine automation requests and integration tests. It does not require a new saved format or a portable history redesign.
