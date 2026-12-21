## Why

The managed renderer currently publishes only PCM16 WAV. Electron’s Disk Render settings support AIFF separately.

## What Changes

Support AIFF as a typed offline format through the existing staged publication path and retain explicit WAV-only restrictions where needed.

## Capabilities

### Modified Capabilities

- `host-execution`: Managed AIFF disk rendering.
