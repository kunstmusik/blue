## Why

A missing Blue Engine or Csound installation is difficult to diagnose before a performance.

## What Changes

- Report the configured Blue Engine and Csound availability from an explicit check without starting audio.
- Verify missing, failing and usable installations and keep non-engine tools available.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Engine availability diagnostics.

## Impact

Persist absolute Blue Engine and Csound library paths for managed playback. Explicit settings take precedence over the environment, then the local bundle and system defaults. Check the draft independently. Keep standalone CSD, file playback and disk rendering separate. Do not expose inactive executable settings or accept raw freeze flags.
