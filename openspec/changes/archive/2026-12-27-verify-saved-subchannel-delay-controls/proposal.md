## Why

Saving and reopening a Subchannel with a delay changes how the playback engine admits a Mixer. Test what a composer can control during playback before extending live changes to its topology.

## What Changes

- Cover a saved manual Post Send feeding a stereo Subchannel Pre delay on a held Clip.
- Verify Send amount changes and cancellation, effect bypass and history during shared playback using the actual sound.
- Distinguish the compiled Mixer from live replacement of its signal paths. Keep pending route changes from being reported as sounding.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Live controls on a compiled Subchannel delay

## Impact

Existing desktop Mixer, typed edits and shared Project Audio. No change to project format, device access or production dependencies.
