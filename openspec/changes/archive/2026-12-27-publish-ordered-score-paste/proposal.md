## Why

A composer pasting a delay, a Send and a trim into a playing Score should hear the whole segment at one block boundary. Publishing a new Send before its processors, even briefly, can feed the wrong signal into a Subchannel and leave a lasting error in downstream delay memory.

## What Changes

- Exercise the Phase 305b typed group through ordinary Score playback on occupied source Pre and Post chains. Verify one adoption for Paste and each settled Undo and Redo.
- Check order, independent processing state, rejection of partial delivery and continuous stereo output against an independent reference.
- Correct any demonstrated defect at the shared routing or delivery boundary. Keep existing effect eligibility and resource limits.

## Capabilities

### Modified Capabilities

- `host-execution` — Atomic delivery of an ordered group of eligible effects and a manual Send to the running Score.

## Impact

Depends on `paste-ordered-mixer-entries` and reuses the occupied Score study from `paste-into-occupied-score-chains`. Affects native Score delivery checks and desktop playback tests. No new clipboard interaction, serialized form, public edit, engine protocol, runtime permission or dependency.
