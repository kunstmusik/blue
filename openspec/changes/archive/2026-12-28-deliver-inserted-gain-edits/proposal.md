## Why

After a composer pastes an automated gain during playback, editing its curve should change the sounding gain without replacing the processor. Authoring a curve on a Score layer and granting the audio writer access are distinct operations.

## What Changes

- Deliver eligible single-lane point edits and their history replays through the confirmed host operation.
- Keep row-only assignment independent of sound. Retain existing deferral for unsupported or unconfirmed edits.
- Check the desktop queue separately from the native update and confirm stereo output.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Deliver confirmed inserted gain point edits to the current Score pass.

## Impact

Desktop live playback coordination and tests. No new controls, persisted fields, protocol changes or shared playback support.
