## Why

A composer should be able to remove the running stereo delay from its original Subchannel. Reusing a retired processor on Undo could bring back old audio or silence the new effect.

## What Changes

- Allow a confirmed removal from the admitted single saved delay at its original Subchannel Pre position. Keep the source, Send and destination alive on the same pass.
- Restore the original authored entry with fresh audio state on Undo after retirement. Retain the confirmed owner if a removal never reaches the engine.
- Keep ownership, capacity, placement and stale reply checks. Do not generalize this to deleting the complete Subchannel or arbitrary effects.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Removing and restoring a saved Subchannel delay

## Impact

Portable shared routing, the host's processor receipt and the shared Player. The native mixer already distinguishes retirement from bypass. No new wire operation.
