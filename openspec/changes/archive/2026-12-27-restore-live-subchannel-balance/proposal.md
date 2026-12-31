## Why

The version-one live route for a new Subchannel has one Balance coordinate. Electron at 3f9ae2263 checks the active panner in packages/blue-app/src/main/live-routing-reconciliation.ts. The Rust projection also checks dormant width and Dual Pan values. Switching back to Balance after editing another mode can therefore leave later supported Mixer changes unheard.

## What Changes

- Keep a new Subchannel's Stereo Pan and Dual Pan choices for replay without publishing incomplete runtime controls.
- Restore live Balance when the active mode qualifies, retaining all dormant coordinates.
- Verify the sounding Send path, project history, level writes and recovery on the same run.

## Capabilities

### Modified Capabilities

- `csd-generation` — Balance recovery on Subchannels added during playback

## Impact

Balance recovery on Subchannels added during playback. No project format change.
