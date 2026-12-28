## Why

A composer moves a running processor beside an insert that could not start, then pastes two copies next to the moved processor. The copies must never appear at its old location. Removing the unavailable insert should unblock those edits without restarting the Score or losing the Master delay.

## What Changes

- Prove ordered recovery from one locally unsupported middle insert on ordinary Score playback. Keep the original mix until the composer removes that insert. Verify the waiting cross-strip move and the entire two-effect paste in order.
- Preserve separate project history steps, original identities, per-copy memory and downstream tails. Check refusal, supersession, cancellation and settled Undo and Redo.
- Keep other blocked edits deferred. Track definition correction, unrelated live insertions during refusal and native preparation failures separately.

## Capabilities

### Modified Capabilities

- `host-execution` — Resolve dependent ordered Score edits after removal of a never-installed insert.

## Impact

Builds on `paste-ordered-mixer-entries` and `publish-ordered-score-paste`. Affects GPUI playback reconciliation, native host verification and controlled Score tests. No new UI, public edit, XML form, engine protocol, runtime grant or dependency.
