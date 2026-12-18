# Edit score layer controls

## Why

Composers need to hear a layer in isolation, silence it or make its label and content easier to see. The current timeline displays project data but cannot edit the layer that owns a phrase.

## What Changes

- Provide Electron-style event mute and solo, rename, color and supported height controls with a shared timeline and header geometry.
- Expose stable layer targets and typed changes to native and WASM consumers and verify save, history and generated events.

## Capabilities

### Modified Capabilities

- `project-editing` adds reversible score layer properties.
- `desktop-workbench` adds score header controls and gesture ownership.

## Impact

The existing XML fields and release configuration stay in place. Full mixer controls, automation and note processor editing have separate owners. Keep those unsupported actions out of the score header.
