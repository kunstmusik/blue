## Why

The portable reader rejects the PianoRoll in `fixtures/smoke-test.blue`. An older TypeScript writer emitted an empty scale before the actual tuning. Electron reads that pair with warning SL-H10.

## What Changes

Recognize the historical placeholder in the shared PianoRoll loader, preserve the authored tuning and reject ambiguous duplicates. Compare the original fixture and focused XML cases on native Rust and WASM with live TypeScript.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-xml` — Read the historical PianoRoll scale pair in projects and standalone SoundObjects.

## Impact

Portable XML and regression checks only. No new format, runtime, asset or dependency.
