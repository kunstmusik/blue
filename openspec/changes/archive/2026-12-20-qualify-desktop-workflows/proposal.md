## Why

A reproducible check should distinguish build and deterministic desktop coverage from physical and platform acceptance. Unsupported systems should explain the limitation before engine discovery.

## What Changes

- Report unsupported managed playback platforms before engine or ZeroMQ discovery. Keep standalone CSD and offline render paths independent.
- Exercise locked GPUI builds and focused headless workflows on Linux and Windows CI in addition to the existing macOS suite.
- Run the cumulative authoring and null playback scenario against the local engine, verify the packaged notices and document the remaining physical and release checks.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Desktop qualification boundaries.

## Impact

Keep platform decisions in native hosts. Use the existing desktop test support and disposable projects. Preserve separate workspaces, production dependencies and all macOS checks. No package release or device access. Cross-platform workflow configuration is distinct from a run on that platform.
