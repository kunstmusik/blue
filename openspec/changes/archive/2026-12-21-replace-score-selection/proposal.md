## Why

Users need to replace selected content without losing timing or collapsing vertical gaps.

## What Changes

- Support replacement from a single SoundObject in the clipboard and paste multiple compatible entries as one PolyObject.
- Test detached content, nonadjacent layers, incompatible destinations, references, fresh descendant identities and exact replay.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — SoundObject clipboard replacement and grouped paste.

## Impact

Prepare all replacement objects and allocate their identities before detaching destinations. Retain original slot and interleaved Track position for undo. Use the copied row offsets, even after the user changes views. AudioClip excerpt replacement requires its own typed operation and separate media evidence.
