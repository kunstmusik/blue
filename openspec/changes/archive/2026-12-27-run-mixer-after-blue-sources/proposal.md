## Why

The Mixer must process the current block after every Blue audio source. Csound assigns a named instrument the first free number. With instrument 2 and no instrument 1 the named Mixer can run first even though its definition appears last in the CSD.

## What Changes

- Preserve the existing named helper when it is already last. Schedule the Mixer explicitly after sparse Blue instruments and generated producers when needed.
- Use the same location for the declaration, score event, compatible companions and runtime metadata. Keep authored assignments unchanged.
- Prove same-block onset in controlled audio and review every intentional output difference against Electron and the existing generation pins.

## Capabilities

### Modified Capabilities

- `csd-generation` — Define the Mixer’s execution order across generated profiles.

## Impact

Rust portable compilation, controlled audio tests, native and WASM reference checks and reviewed generation baselines only as needed. This is an intentional timing correction for sparse Electron and Java projects. No project migration or automatic writes.
