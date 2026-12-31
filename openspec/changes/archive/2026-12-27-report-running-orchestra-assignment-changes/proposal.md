## Why

After changing an instrument number, a composer needs to know which assignment the next Score attack will use. The existing routed pass keeps its compiled assignments. A general next-Play notice leaves this distinction implicit. The current Mixer tests largely exercise this boundary with simulated receipts.

## What Changes

- Tell the composer when held notes and later ordinary Score notes are still governed by the earlier assignment table.
- Exercise renumber, disable, removal, number reuse, Undo and Redo through routed playback and project history. Compare the compiled assignment and strip identities with the authored ones.
- On a continuing stereo performance, independently measure the held voice, later attack, original strip gate and release after Undo. Check that a muted replacement cannot silence an unrelated sounding owner.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Distinguish a retained Score assignment from the current Orchestra row during routed playback.

## Impact

This [Phase 266](../../roadmap.md#dynamic-mixer-gesture-parity) increment concerns the Rust routing companion, desktop playback feedback and silent engine tests. It introduces no new live instrument replacement or note scheduling. Track mutations, dynamic Orchestra activation, shared playback, pan, faders and meters require separate evidence in the [gesture matrix](../../specs/desktop-workbench/live-mixer-gestures.md).
