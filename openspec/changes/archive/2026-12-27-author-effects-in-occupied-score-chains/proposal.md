## Why

Composers need to distinguish creating an effect at the end of a chain from dropping one at a particular row. The existing empty Master Post checks cannot distinguish the two positions. A duplicate must also start independently while other delays continue ringing.

## What Changes

Exercise New, Cancel, a user library row drop, Duplicate, Cut, Undo and Redo in occupied Score Pre and Post chains. Verify placement, independent instances, cancellation, project history, persistence and measured stereo audio.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Create and transfer qualified effects in occupied Score chains while retaining unaffected audio.

## Impact

Phase 305d desktop regression coverage. Reuse the existing gestures, local library, history and Score playback services. Keep initially silent strips, initially bypassed entries, grouped transfers and additional drop targets separate. No change to supported processors, persistence or public protocols.
