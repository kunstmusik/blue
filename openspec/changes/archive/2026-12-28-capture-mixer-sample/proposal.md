## Why

A project can name a sample without granting access to its directory. The Mixer needs immutable source bytes and a way to reject changed inputs before offering a new reader to the engine.

## What Changes

Capture and revalidate a single authorized mono WAV using the existing host media policies. Keep this boundary independent of opening a project and publishing audio.

## Capabilities

### Modified Capabilities

- `host-execution` — Apply the host audio grant to a prepared Mixer sample.

## Impact

Rust host media code and disposable tests only. No implicit permission on project open or change to the engine, XML, WASM or desktop.
