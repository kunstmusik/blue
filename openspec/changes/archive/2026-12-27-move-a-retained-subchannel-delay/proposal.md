## Why

A delay that was already running at startup should retain its history when moved between supported points in the running Mixer.

## What Changes

- Move the original enabled delay from its Subchannel Pre site to Master Post and back on the same pass.
- Keep its identity and queued audio through an acknowledged change. Refuse a replacement or simultaneous unsupported change without redirecting the old processor.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Move a retained Subchannel delay during shared playback

## Impact

The single saved stereo delay, one original Subchannel and manual Send in supported shared playback. Additional processors, automated moves and arbitrary DSP remain separate.
